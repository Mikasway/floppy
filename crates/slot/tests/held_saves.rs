//! A save the card refuses is never lost, never hidden by another one, and never undone by an
//! older resume state.

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{app_playing_with, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot::audio::StubSink;
use slot::card_log::CardWrites;
use slot::held_saves::{HeldSaves, Job, Resume};
use slot::persist::{self, SavWrite, Snapshot};
use slot::session::Session;
use slot_input::Action;
use slot_store::{Core, Platform, StateRing};

const GBA: Platform = Platform::Gba;

#[derive(Clone)]
struct Playing {
    sav: Arc<Mutex<Vec<u8>>>,
    state: Option<Vec<u8>>,
}

impl Snapshot for Playing {
    fn state(&self) -> Option<Vec<u8>> {
        self.state.clone()
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        Some(self.sav.lock().unwrap().clone())
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _state: Vec<u8>) {}
}

fn playing(root: &Path, sav: u8, state: Option<Vec<u8>>) -> (App, Arc<Mutex<Vec<u8>>>) {
    let sav = Arc::new(Mutex::new(vec![sav; 32]));
    let game = Playing {
        sav: sav.clone(),
        state,
    };
    (app_playing_with(root, "Emerald", Box::new(game)), sav)
}

/// A file where the folder should be: every write under it fails.
fn block(root: &Path, dir: &str) {
    let dir = root.join(dir);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::write(&dir, b"").unwrap();
}

fn unblock(root: &Path, dir: &str) {
    std::fs::remove_file(root.join(dir)).unwrap();
}

fn sav(root: &Path) -> Option<Vec<u8>> {
    persist::read_sav(root, GBA, "Emerald").unwrap()
}

fn resume(root: &Path) -> Option<Vec<u8>> {
    persist::read_resume(root, GBA, Core::Mgba, "Emerald").unwrap()
}

fn job(root: &Path, stem: &str, sav: &[u8], resume: Resume) -> Job {
    Job {
        root: root.to_owned(),
        platform: GBA,
        core: Core::Mgba,
        stem: stem.into(),
        sav: Some(sav.to_vec()),
        resume,
        verb: "test",
    }
}

#[test]
fn a_resume_state_the_card_refuses_does_not_cost_the_save() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, _) = playing(d.path(), 7, Some(vec![3; 64]));
    block(d.path(), "States");
    a.apply(Action::PowerTap);
    assert_eq!(sav(d.path()), Some(vec![7; 32]));
}

#[test]
fn a_core_that_gives_no_state_still_saves_the_game() {
    let d = tmp_root_with_carts(&["Emerald", "Zzz"]);
    let (mut a, save) = playing(d.path(), 7, None);
    a.apply(Action::PowerPress);
    assert_eq!(sav(d.path()), Some(vec![7; 32]), "power");
    *save.lock().unwrap() = vec![8; 32];
    a.apply(Action::Eject);
    a.settle_saves();
    assert_eq!(sav(d.path()), Some(vec![8; 32]), "eject");
}

#[test]
fn a_save_refused_at_eject_is_tried_again_until_it_lands() {
    let d = tmp_root_with_carts(&["Emerald", "Zzz"]);
    let (mut a, _) = playing(d.path(), 7, Some(vec![3; 64]));
    block(d.path(), "Saves");
    block(d.path(), "States");
    a.apply(Action::Eject);
    a.settle_saves();
    a.tick_ms(1_000);
    assert!(a.card_alarm());
    let (file, _) = a.failing_save().expect("the alarm names no file");
    assert_eq!(file, "Emerald.sav");
    assert_eq!(a.held_sav(GBA, "Emerald"), Some(vec![7; 32]));
    assert_eq!(a.held_resume(GBA, Core::Mgba, "Emerald"), Some(vec![3; 64]));
    unblock(d.path(), "Saves");
    unblock(d.path(), "States");
    let end = Instant::now() + Duration::from_secs(10);
    let mut ms = 12_000;
    while a.failing_save().is_some() && Instant::now() < end {
        a.tick_ms(ms);
        ms += 20;
        std::thread::sleep(Duration::from_millis(5));
    }
    a.tick_ms(ms);
    assert_eq!(sav(d.path()), Some(vec![7; 32]));
    assert_eq!(resume(d.path()), Some(vec![3; 64]));
    assert!(!a.card_alarm(), "the alarm stayed once the save landed");
}

#[test]
fn another_games_save_does_not_hide_the_one_that_failed() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    block(d.path(), "Saves");
    assert!(
        !held
            .write(
                job(d.path(), "Emerald (Europe)", &[7; 32], Resume::Keep),
                &card
            )
            .ok
    );
    unblock(d.path(), "Saves");
    assert!(
        held.write(job(d.path(), "Ruby", &[1; 32], Resume::Keep), &card)
            .ok
    );
    assert!(card.failing(), "Ruby landing cleared Emerald's alarm");
    assert_eq!(held.failing().unwrap().0, "Emerald.sav");
    assert!(held.retry(&card));
    assert!(!card.failing());
    assert_eq!(
        persist::read_sav(d.path(), GBA, "Emerald (Europe)").unwrap(),
        Some(vec![7; 32])
    );
}

/// A blank save over a good one wants a copy first: with no room for it nothing is written, on
/// a card that still reads.
fn hold_a_blank(root: &Path) -> (HeldSaves, CardWrites) {
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    let good: Vec<u8> = (0..1024u32).map(|i| (i % 251) as u8).collect();
    persist::write_sav(root, GBA, "Emerald", &good).unwrap();
    std::fs::write(root.join("Backups"), b"").unwrap();
    held.write(job(root, "Emerald", &[0; 1024], Resume::Keep), &card);
    assert!(card.failing());
    assert_eq!(sav(root), Some(good));
    (held, card)
}

/// What the web page or a computer does.
fn send(root: &Path, sav: &[u8]) {
    std::fs::write(root.join("Saves/GBA/Emerald.sav"), sav).unwrap();
}

#[test]
fn a_save_that_came_meanwhile_wins_and_the_held_one_is_kept_aside() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = hold_a_blank(d.path());
    send(d.path(), &[5; 32]);
    unblock(d.path(), "Backups");
    assert!(held.retry(&card));
    assert_eq!(sav(d.path()), Some(vec![5; 32]));
    assert_eq!(kept(d.path()), vec![vec![0; 1024]]);
    assert!(!card.failing());
}

/// The resume state can be neither read nor replaced, only renamed.
fn refuse_resume(root: &Path) -> std::path::PathBuf {
    let dir = root.join("States/GBA/mgba/Emerald");
    std::fs::create_dir_all(dir.join("resume.state/old")).unwrap();
    dir
}

/// The minute writes the save, the next tick its resume state: a card full in between left the
/// old resume state to undo the save.
#[test]
fn a_resume_refused_after_its_save_landed_takes_the_old_one_away() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    persist::write_sav(d.path(), GBA, "Emerald", &[1; 32]).unwrap();
    let dir = refuse_resume(d.path());
    held.write(job(d.path(), "Emerald", &[2; 32], Resume::Keep), &card);
    assert!(dir.join("resume.state").exists());
    let resume = Resume::Write(vec![3; 64]);
    assert!(
        !held
            .write(job(d.path(), "Emerald", &[2; 32], resume), &card)
            .ok
    );
    assert!(!dir.join("resume.state").exists());
    assert!(dir.join("resume-before.state").exists());
    assert!(card.failing(), "the resume state is still only in memory");
}

#[test]
fn a_held_resume_state_does_not_undo_a_save_from_another_console() {
    for launched in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        block(d.path(), "States");
        let resume = Resume::Write(vec![1; 64]);
        held.write(job(d.path(), "Emerald", &[1; 32], resume), &card);
        unblock(d.path(), "States");
        slot::sync::files::put(d.path(), "Saves/GBA/Emerald.sav", &[2; 32], 0).unwrap();
        if launched {
            assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
        }
        assert!(held.retry(&card));
        assert_eq!(self::resume(d.path()), None);
        assert_eq!(sav(d.path()), Some(vec![2; 32]));
    }
}

const RESUME: &str = "States/GBA/mgba/Emerald/resume.state";

/// Every copy of the resume state in `Backups/saves`.
fn kept_resumes(root: &Path) -> Vec<Vec<u8>> {
    let days = std::fs::read_dir(root.join("Backups/saves"));
    let days = days.into_iter().flatten().flatten();
    let dirs = days.filter_map(|day| std::fs::read_dir(day.path().join(RESUME).parent()?).ok());
    let mut all: Vec<_> = dirs
        .flatten()
        .map(|file| std::fs::read(file.unwrap().path()).unwrap())
        .collect();
    all.sort();
    all
}

/// A resume state refused by a card that answers, its save landed, and one the page sends then.
fn hold_a_resume_then_send(root: &Path) -> (HeldSaves, CardWrites) {
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    block(root, "States");
    let state = Resume::Write(vec![1; 64]);
    held.write(job(root, "Emerald", &[1; 32], state), &card);
    assert!(!held.is_empty());
    unblock(root, "States");
    persist::write_resume(root, GBA, Core::Mgba, "Emerald", &[2; 64]).unwrap();
    (held, card)
}

#[test]
fn a_resume_state_sent_meanwhile_wins_and_the_held_one_is_kept_aside() {
    for launched in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = hold_a_resume_then_send(d.path());
        if launched {
            assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
        }
        assert!(held.retry(&card));
        assert_eq!(resume(d.path()), Some(vec![2; 64]));
        assert_eq!(kept_resumes(d.path()), [vec![1; 64]]);
        assert!(!card.failing());
        assert!(!held.ahead(GBA, Core::Mgba, "Emerald"), "left out");
    }
}

#[test]
fn a_held_resume_state_stays_until_it_is_copied() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = hold_a_resume_then_send(d.path());
    block(d.path(), "Backups");
    assert!(!held.retry(&card), "let go of without a copy");
    assert!(card.failing());
    assert_eq!(resume(d.path()), Some(vec![2; 64]));
    unblock(d.path(), "Backups");
    assert!(held.retry(&card));
    assert_eq!(resume(d.path()), Some(vec![2; 64]));
    assert_eq!(kept_resumes(d.path()), [vec![1; 64]]);
}

/// The card pulled out, an empty folder in its place that takes nothing, then back.
#[test]
fn a_card_pulled_out_and_back_gets_the_held_resume_state() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    let old = Resume::Write(vec![2; 64]);
    held.write(job(d.path(), "Emerald", &[0; 32], old), &card);
    let away = tempfile::tempdir().unwrap();
    std::fs::rename(d.path().join("States"), away.path().join("States")).unwrap();
    std::fs::rename(d.path().join("Saves"), away.path().join("Saves")).unwrap();
    // Every write fails, and nothing is there.
    std::fs::write(d.path().join("Saves"), b"").unwrap();
    std::fs::write(d.path().join("States"), b"").unwrap();
    let state = Resume::Write(vec![1; 64]);
    held.write(job(d.path(), "Emerald", &[1; 32], state), &card);
    unblock(d.path(), "Saves");
    unblock(d.path(), "States");
    std::fs::rename(away.path().join("States"), d.path().join("States")).unwrap();
    std::fs::rename(away.path().join("Saves"), d.path().join("Saves")).unwrap();
    assert!(held.retry(&card));
    assert_eq!(sav(d.path()), Some(vec![1; 32]));
    assert_eq!(resume(d.path()), Some(vec![1; 64]), "the old one won");
    assert!(!held.ahead(GBA, Core::Mgba, "Emerald"));
}

/// The game goes on from the card's while the copy of the held one is still refused.
#[test]
fn a_resume_state_that_gave_way_outlives_the_next_write() {
    for refused in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = hold_a_resume_then_send(d.path());
        block(d.path(), "Backups");
        assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
        let away = d.path().join("away");
        if refused {
            std::fs::rename(d.path().join("States"), &away).unwrap();
            block(d.path(), "States");
        }
        let next = Resume::Write(vec![3; 64]);
        held.write(job(d.path(), "Emerald", &[1; 32], next), &card);
        assert!(card.failing(), "said to be safe");
        if refused {
            unblock(d.path(), "States");
            std::fs::rename(&away, d.path().join("States")).unwrap();
        }
        unblock(d.path(), "Backups");
        assert!(held.retry(&card));
        assert!(kept_resumes(d.path()).contains(&vec![1; 64]));
    }
}

/// The game went on from the held one, and writes before the card is tried again.
#[test]
fn the_next_write_copies_a_resume_state_it_never_saw() {
    for known in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        let dir = refuse_resume(d.path());
        std::fs::create_dir_all(dir.join("resume-before.state/old")).unwrap();
        if known {
            std::fs::remove_dir_all(&dir).unwrap();
            block(d.path(), "States");
        }
        let state = |v: u8| Resume::Write(vec![v; 64]);
        held.write(job(d.path(), "Emerald", &[1; 32], state(1)), &card);
        match known {
            true => unblock(d.path(), "States"),
            false => std::fs::remove_dir_all(&dir).unwrap(),
        }
        persist::write_resume(d.path(), GBA, Core::Mgba, "Emerald", &[2; 64]).unwrap();
        block(d.path(), "Backups");
        held.write(job(d.path(), "Emerald", &[1; 32], state(3)), &card);
        assert_eq!(resume(d.path()), Some(vec![2; 64]), "replaced with no copy");
        assert!(card.failing());
        unblock(d.path(), "Backups");
        held.write(job(d.path(), "Emerald", &[1; 32], state(4)), &card);
        assert!(held.retry(&card));
        assert_eq!(resume(d.path()), Some(vec![4; 64]));
        assert!(kept_resumes(d.path()).contains(&vec![2; 64]));
        assert_eq!(kept_resumes(d.path()).contains(&vec![1; 64]), known);
    }
}

/// The card is tried again before the game, started from the held one, writes its next.
#[test]
fn a_resume_state_the_game_never_saw_is_copied_after_a_retry_too() {
    for launched in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = hold_a_resume_then_send(d.path());
        assert!(held.retry(&card));
        if launched {
            assert_eq!(held.resume(GBA, Core::Mgba, "Emerald", &card), None);
            held.read_resume(d.path(), GBA, Core::Mgba, "Emerald", Ok(()), &card);
        }
        let next = Resume::Write(vec![3; 64]);
        held.write(job(d.path(), "Emerald", &[1; 32], next), &card);
        assert_eq!(resume(d.path()), Some(vec![3; 64]));
        // Started from the card's, the game is that one's own.
        assert_eq!(kept_resumes(d.path()).contains(&vec![2; 64]), !launched);
    }
}

/// The card's could not be read at the time: nothing says which came first, both stay.
#[test]
fn a_resume_state_nobody_could_read_is_copied_before_it_is_replaced() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    let dir = refuse_resume(d.path());
    std::fs::create_dir_all(dir.join("resume-before.state/old")).unwrap();
    let state = Resume::Write(vec![1; 64]);
    held.write(job(d.path(), "Emerald", &[1; 32], state), &card);
    std::fs::remove_dir_all(&dir).unwrap();
    persist::write_resume(d.path(), GBA, Core::Mgba, "Emerald", &[2; 64]).unwrap();
    block(d.path(), "Backups");
    assert!(!held.retry(&card));
    assert_eq!(resume(d.path()), Some(vec![2; 64]), "replaced with no copy");
    unblock(d.path(), "Backups");
    assert!(held.retry(&card));
    assert_eq!(resume(d.path()), Some(vec![1; 64]));
    assert_eq!(kept_resumes(d.path()), [vec![2; 64]]);
}

#[test]
fn a_held_save_does_not_bring_back_one_deleted_meanwhile() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = hold_a_blank(d.path());
    std::fs::remove_file(d.path().join("Saves/GBA/Emerald.sav")).unwrap();
    assert!(!held.retry(&card), "let go of without a copy");
    unblock(d.path(), "Backups");
    assert!(held.retry(&card));
    assert_eq!(sav(d.path()), None);
    assert_eq!(kept(d.path()), vec![vec![0; 1024]]);
}

/// Its own save landing is not one from elsewhere.
#[test]
fn a_held_save_and_its_resume_state_both_land() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    block(d.path(), "Saves");
    block(d.path(), "States");
    let state = Resume::Write(vec![3; 64]);
    held.write(job(d.path(), "Emerald", &[2; 32], state), &card);
    assert!(held.resume(GBA, Core::Mgba, "Emerald", &card).is_some());
    unblock(d.path(), "Saves");
    assert!(!held.retry(&card));
    unblock(d.path(), "States");
    assert!(held.retry(&card));
    assert_eq!(sav(d.path()), Some(vec![2; 32]));
    assert_eq!(resume(d.path()), Some(vec![3; 64]));
    assert!(kept(d.path()).is_empty());
}

/// The card refused everything for a while, then took both: the next launch resumes.
#[test]
fn a_resume_state_that_lands_late_is_the_one_to_start_from() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    let dir = refuse_resume(d.path());
    std::fs::create_dir_all(dir.join("resume-before.state/old")).unwrap();
    block(d.path(), "Saves");
    let state = Resume::Write(vec![3; 64]);
    held.write(job(d.path(), "Emerald", &[2; 32], state), &card);
    assert!(held.ahead(GBA, Core::Mgba, "Emerald"));
    unblock(d.path(), "Saves");
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(held.retry(&card));
    assert_eq!(resume(d.path()), Some(vec![3; 64]));
    assert!(
        !held.ahead(GBA, Core::Mgba, "Emerald"),
        "a launch would leave it out"
    );
}

/// A save held from a card that could not be read, then one put there: nothing says which was
/// there first.
fn hold_unread(root: &Path) -> (HeldSaves, CardWrites) {
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    let path = root.join("Saves/GBA/Emerald.sav");
    std::fs::create_dir_all(path.join("bad")).unwrap();
    std::fs::write(root.join("Backups"), b"").unwrap();
    held.write(job(root, "Emerald", &[2; 32], Resume::Keep), &card);
    assert!(card.failing(), "nothing was refused");
    std::fs::remove_dir_all(&path).unwrap();
    send(root, &[5; 32]);
    (held, card)
}

#[test]
fn a_save_found_on_a_card_that_could_not_be_read_is_kept_aside() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = hold_unread(d.path());
    unblock(d.path(), "Backups");
    held.retry(&card);
    assert_eq!(sav(d.path()), Some(vec![2; 32]));
    assert_eq!(kept(d.path()), vec![vec![5; 32]]);
}

#[test]
fn a_save_that_cannot_be_kept_aside_is_not_written_over() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = hold_unread(d.path());
    assert!(!held.retry(&card));
    assert_eq!(sav(d.path()), Some(vec![5; 32]), "lost without a copy");
    assert_eq!(held.sav(GBA, "Emerald", &card), Some(vec![2; 32]));
    assert!(card.failing());
    unblock(d.path(), "Backups");
    assert!(held.retry(&card));
    assert_eq!(sav(d.path()), Some(vec![2; 32]));
    assert_eq!(kept(d.path()), vec![vec![5; 32]]);
}

/// The minute, the eject and the power button all write before the retry's ten seconds.
#[test]
fn the_next_write_keeps_an_unknown_save_aside_too() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = hold_unread(d.path());
    let next = |v: u8| job(d.path(), "Emerald", &[v; 32], Resume::Keep);
    assert!(!held.write(next(3), &card).ok);
    assert_eq!(sav(d.path()), Some(vec![5; 32]), "lost without a copy");
    assert_eq!(held.sav(GBA, "Emerald", &card), Some(vec![3; 32]));
    unblock(d.path(), "Backups");
    assert!(held.write(next(4), &card).ok);
    assert_eq!(sav(d.path()), Some(vec![4; 32]));
    assert_eq!(kept(d.path()), vec![vec![5; 32]]);
    assert!(!card.failing());
}

/// The game goes on from the card's save while `Backups` takes nothing: its next writes must
/// not drop the held one.
#[test]
fn a_held_save_that_gave_way_stays_until_it_is_copied() {
    for next in [5, 6] {
        let d = tempfile::tempdir().unwrap();
        let (held, card) = hold_a_blank(d.path());
        send(d.path(), &[5; 32]);
        assert_eq!(held.sav(GBA, "Emerald", &card), None);
        held.saw(GBA, "Emerald", Some(&[5; 32]));
        held.write(job(d.path(), "Emerald", &[next; 32], Resume::Keep), &card);
        assert_eq!(sav(d.path()), Some(vec![next; 32]));
        assert!(!held.is_empty(), "{next}: gone without a copy");
        assert!(card.failing(), "{next}: the alarm went off");
        assert_eq!(held.failing().unwrap().0, "Emerald.sav");
        assert!(!held.retry(&card));
        unblock(d.path(), "Backups");
        assert!(held.retry(&card));
        assert_eq!(sav(d.path()), Some(vec![next; 32]));
        assert_eq!(kept(d.path()), vec![vec![0; 1024]]);
        assert!(!card.failing());
    }
}

/// One core's resume state landing says nothing of another's, older than the save.
#[test]
fn a_resume_state_landing_for_one_core_does_not_vouch_for_another() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    let refuse = |core: &str| {
        let dir = d.path().join("States/GBA").join(core).join("Emerald");
        std::fs::create_dir_all(dir.join("resume.state/old")).unwrap();
        std::fs::create_dir_all(dir.join("resume-before.state/old")).unwrap();
        dir
    };
    let (mgba, _) = (refuse("mgba"), refuse("gpsp"));
    let state = Resume::Write(vec![3; 64]);
    held.write(job(d.path(), "Emerald", &[1; 32], state), &card);
    let mut other = job(d.path(), "Emerald", &[2; 32], Resume::Missing);
    other.core = Core::Gpsp;
    held.write(other, &card);
    assert!(held.wants_resume(GBA, Core::Gpsp, "Emerald"));
    std::fs::remove_dir_all(mgba).unwrap();
    assert!(held.retry(&card));
    assert!(held.wants_resume(GBA, Core::Gpsp, "Emerald"));
}

#[test]
fn a_resume_state_the_core_refused_does_not_come_back() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    block(d.path(), "States");
    let state = Resume::Write(vec![3; 64]);
    held.write(job(d.path(), "Emerald", &[2; 32], state), &card);
    unblock(d.path(), "States");
    held.forget_resume(GBA, Core::Mgba, "Emerald", &card);
    assert!(held.retry(&card));
    assert_eq!(resume(d.path()), None);
    assert!(!card.failing());
}

/// A sector gone bad under the old save: neither read nor copied, only renamed.
#[test]
fn an_old_save_the_card_cannot_read_does_not_stop_the_new_one() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("Saves/GBA/Emerald.sav");
    std::fs::create_dir_all(path.join("bad")).unwrap();
    assert!(persist::read_sav(d.path(), GBA, "Emerald").is_err());
    persist::write_sav(d.path(), GBA, "Emerald", &[7; 32]).unwrap();
    assert_eq!(sav(d.path()), Some(vec![7; 32]));
}

/// Every copy in `Backups/saves`.
fn kept(root: &Path) -> Vec<Vec<u8>> {
    let day = slot::sync::files::day(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    );
    let dir = root.join("Backups/saves").join(day).join("Saves/GBA");
    std::fs::read_dir(dir).map_or(Vec::new(), |d| {
        d.map(|e| std::fs::read(e.unwrap().path()).unwrap())
            .collect()
    })
}

#[test]
fn an_empty_blank_or_cut_save_never_costs_the_good_one() {
    let d = tempfile::tempdir().unwrap();
    let good: Vec<u8> = (0..1024u32).map(|i| (i % 251) as u8).collect();
    let put = |s: &[u8]| persist::write_sav(d.path(), GBA, "Emerald", s).unwrap();
    assert_eq!(put(&good), SavWrite::New);
    assert_eq!(put(&[]), SavWrite::Same);
    assert_eq!(sav(d.path()).as_ref(), Some(&good), "an empty save landed");
    assert!(kept(d.path()).is_empty());
    assert_eq!(put(&[0xff; 1024]), SavWrite::Replaced);
    assert_eq!(kept(d.path()), vec![good.clone()]);
}

#[test]
fn an_unreadable_save_is_kept_aside_before_it_is_replaced() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("Saves/GBA/Emerald.sav");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let broken = b"#RZIPv\x01#cut".to_vec();
    std::fs::write(&path, &broken).unwrap();
    persist::write_sav(d.path(), GBA, "Emerald", &[7; 32]).unwrap();
    assert_eq!(kept(d.path()), vec![broken]);
    assert_eq!(sav(d.path()), Some(vec![7; 32]));
}

#[test]
fn an_empty_sav_leaves_the_srm_beside_it_to_be_read() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Saves/GBA");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Emerald.sav"), b"").unwrap();
    std::fs::write(dir.join("Emerald.srm"), [7; 32]).unwrap();
    assert_eq!(sav(d.path()), Some(vec![7; 32]));
}

/// What a cut leaves: the temporary file part-written, the save untouched. A control: writes
/// were already atomic.
#[test]
fn a_cut_while_writing_leaves_the_last_good_save() {
    let d = tempfile::tempdir().unwrap();
    persist::write_sav(d.path(), GBA, "Emerald", &[7; 32]).unwrap();
    std::fs::write(d.path().join("Saves/GBA/.Emerald.sav.1.0.tmp"), [9; 5]).unwrap();
    slot_store::sweep_temps(&d.path().join("Saves"));
    assert_eq!(sav(d.path()), Some(vec![7; 32]));
    assert_eq!(
        std::fs::read_dir(d.path().join("Saves/GBA"))
            .unwrap()
            .count(),
        1
    );
}

/// Gambatte, Snes9x and the NES cores keep the save in their states: the resume state left
/// from before an in-game save would undo it after a power cut.
#[test]
fn a_save_made_in_the_game_brings_the_resume_state_along() {
    let d = tmp_root_with_carts(&["Emerald"]);
    persist::write_sav(d.path(), GBA, "Emerald", &[1; 32]).unwrap();
    let ring = StateRing::new(d.path(), GBA, Core::Mgba, "Emerald");
    ring.write_resume(b"from before the save").unwrap();
    let (mut a, _) = playing(d.path(), 2, Some(vec![3; 64]));
    a.tick_ms(60_000);
    a.settle_saves();
    a.tick_ms(60_020);
    a.settle_saves();
    assert_eq!(sav(d.path()), Some(vec![2; 32]));
    assert_eq!(resume(d.path()), Some(vec![3; 64]));
}

#[test]
fn a_game_that_saves_all_the_time_does_not_write_its_resume_every_minute() {
    let d = tmp_root_with_carts(&["Emerald"]);
    persist::write_sav(d.path(), GBA, "Emerald", &[1; 32]).unwrap();
    let (mut a, save) = playing(d.path(), 2, Some(vec![3; 64]));
    a.tick_ms(60_000);
    a.settle_saves();
    a.tick_ms(60_020);
    a.settle_saves();
    // Two saves a minute apart are a player's: both are brought along.
    let ring = StateRing::new(d.path(), GBA, Core::Mgba, "Emerald");
    ring.write_resume(b"from the first save").unwrap();
    *save.lock().unwrap() = vec![3; 32];
    a.tick_ms(120_050);
    a.settle_saves();
    a.tick_ms(120_070);
    a.settle_saves();
    assert_eq!(resume(d.path()), Some(vec![3; 64]));
    std::fs::remove_dir_all(d.path().join("States")).unwrap();
    for (ms, v) in [(180_200, 4), (240_300, 5)] {
        *save.lock().unwrap() = vec![v; 32];
        a.tick_ms(ms);
        a.settle_saves();
        a.tick_ms(ms + 20);
        a.settle_saves();
        assert_eq!(sav(d.path()), Some(vec![v; 32]));
    }
    assert_eq!(resume(d.path()), None);
    // It stops: its last save is brought along without waiting for the five minutes.
    a.tick_ms(300_500);
    a.settle_saves();
    a.tick_ms(300_520);
    a.settle_saves();
    assert_eq!(resume(d.path()), Some(vec![3; 64]));
}

#[test]
fn a_resume_state_older_than_its_save_is_set_aside() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    let ring = StateRing::new(d.path(), GBA, Core::Mgba, "Emerald");
    ring.write_resume(b"old").unwrap();
    held.write(job(d.path(), "Emerald", &[1; 32], Resume::Keep), &card);
    assert!(ring.has_resume(), "a minute's save took the resume away");
    held.write(job(d.path(), "Emerald", &[2; 32], Resume::Missing), &card);
    assert!(!ring.has_resume());
    let aside = d.path().join("States/GBA/mgba/Emerald/resume-before.state");
    assert_eq!(std::fs::read(aside).unwrap(), b"old");
}

fn until(s: &mut Session, what: &str, done: impl Fn(&Session) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(s) {
        assert!(Instant::now() < end, "{what}: {:?}", s.app().phase());
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The save is only in memory: putting the game back in must not start from the card's.
#[test]
fn a_game_put_back_in_starts_from_the_save_the_card_refused() {
    let d = tmp_root_with_carts(&["Emerald", "Zzz"]);
    persist::write_sav(d.path(), GBA, "Emerald", &[5; 8192]).unwrap();
    common::clocked(d.path());
    let mut s = Session::boot_with(d.path().to_owned(), Box::new(StubSink::new()));
    let ready = |s: &Session| matches!(s.app().phase(), Phase::Playing { .. });
    s.app_mut().apply(Action::Insert);
    until(&mut s, "never played", ready);
    block(d.path(), "Saves");
    s.app_mut().apply(Action::Eject);
    until(&mut s, "never came out", |s| {
        matches!(s.app().phase(), Phase::Shelf)
    });
    // The eject writes on a thread of its own, which may outlast the way out.
    s.app_mut().finish_writes();
    assert_eq!(s.app().held_sav(GBA, "Emerald"), Some(vec![5; 8192]));
    s.app_mut().apply(Action::Insert);
    until(&mut s, "never played again", ready);
    let game = s.emu().unwrap().snapshot();
    assert_eq!(game.save_ram(), Some(vec![5; 8192]));
    assert!(game.save_ram_trusted(), "its save would not be written");
}

#[test]
fn a_held_resume_state_does_not_come_back_over_a_newer_save() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    block(d.path(), "States");
    let old = Resume::Write(vec![1; 64]);
    held.write(job(d.path(), "Emerald", &[1; 32], old), &card);
    assert!(card.failing());
    unblock(d.path(), "States");
    held.write(job(d.path(), "Emerald", &[2; 32], Resume::Keep), &card);
    assert!(held.retry(&card));
    assert!(!card.failing());
    assert_eq!(resume(d.path()), None);
}

/// The mock's state is its frame count: only the resume state starts it that high.
#[test]
fn a_game_put_back_in_starts_from_the_resume_state_that_landed_late() {
    let d = tmp_root_with_carts(&["Emerald", "Zzz"]);
    persist::write_sav(d.path(), GBA, "Emerald", &[5; 8192]).unwrap();
    let ring = StateRing::new(d.path(), GBA, Core::Mgba, "Emerald");
    ring.write_resume(&500_000u64.to_le_bytes()).unwrap();
    common::clocked(d.path());
    let mut s = Session::boot_with(d.path().to_owned(), Box::new(StubSink::new()));
    let ready = |s: &Session| matches!(s.app().phase(), Phase::Playing { .. });
    s.app_mut().apply(Action::Insert);
    until(&mut s, "never played", ready);
    std::fs::remove_dir_all(d.path().join("States")).unwrap();
    let dir = refuse_resume(d.path());
    std::fs::create_dir_all(dir.join("resume-before.state/old")).unwrap();
    block(d.path(), "Saves");
    s.app_mut().apply(Action::Eject);
    until(&mut s, "never came out", |s| {
        matches!(s.app().phase(), Phase::Shelf)
    });
    // The eject writes on a thread of its own, which may outlast the way out.
    s.app_mut().finish_writes();
    assert!(s.app().failing_save().is_some());
    unblock(d.path(), "Saves");
    std::fs::remove_dir_all(&dir).unwrap();
    s.app_mut().settle_saves();
    assert!(s.app().failing_save().is_none());
    assert!(ring.has_resume());
    s.app_mut().apply(Action::Insert);
    until(&mut s, "never played again", ready);
    let state = s.emu().unwrap().snapshot().state().unwrap();
    let frames = u64::from_le_bytes(state.try_into().unwrap());
    assert!(frames >= 500_000, "started cold, at {frames}");
}
