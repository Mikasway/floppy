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

#[test]
fn a_save_that_came_meanwhile_is_kept_aside_by_the_retry() {
    let d = tempfile::tempdir().unwrap();
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    block(d.path(), "Saves");
    held.write(job(d.path(), "Emerald", &[7; 32], Resume::Keep), &card);
    unblock(d.path(), "Saves");
    persist::write_sav(d.path(), GBA, "Emerald", &[5; 32]).unwrap();
    assert!(held.retry(&card));
    assert_eq!(sav(d.path()), Some(vec![7; 32]));
    assert_eq!(kept(d.path()), vec![vec![5; 32]]);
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

/// What a cut leaves: the temporary file part-written, the save untouched.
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
    std::fs::remove_dir_all(d.path().join("States")).unwrap();
    for (ms, v) in [(120_100, 4), (180_200, 5)] {
        *save.lock().unwrap() = vec![v; 32];
        a.tick_ms(ms);
        a.settle_saves();
        a.tick_ms(ms + 20);
        a.settle_saves();
        assert_eq!(sav(d.path()), Some(vec![v; 32]));
    }
    assert_eq!(resume(d.path()), None);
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
