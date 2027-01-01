//! When the shelf has the saves sent to RomM, and what it says of it.

mod common;

use std::sync::{Arc, Mutex};

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::App;
use slot::card_log::CardWrites;
use slot::core_file::CoreFile;
use slot::held_saves::{Job, Resume};
use slot::romm::{RommEvent, RommJob, RommJobs};
use slot_input::{Action, Millis};
use slot_store::{write_slot_state, Core, Platform, SlotState};
use slot_ui::Toast;
use tempfile::TempDir;

#[derive(Clone, Default)]
struct Script {
    asked: Arc<Mutex<Vec<RommJob>>>,
    events: Arc<Mutex<Vec<RommEvent>>>,
}

impl RommJobs for Script {
    fn ask(&mut self, job: RommJob) {
        self.asked.lock().unwrap().push(job);
    }

    fn take(&mut self) -> Option<RommEvent> {
        self.events.lock().unwrap().pop()
    }
}

impl Script {
    fn passes(&self) -> usize {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|j| **j == RommJob::Saves).count()
    }

    fn say(&self, a: &mut App, event: RommEvent) {
        self.events.lock().unwrap().push(event);
        advance(a, 1);
    }
}

fn advance(a: &mut App, ms: Millis) {
    a.tick_ms(a.now() + ms);
}

fn paired() -> (TempDir, App, Script) {
    let d = tmp_root_with_carts(&["Emerald"]);
    let state = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    common::connect(&mut a);
    a.romm.server = "romm.local".into();
    a.romm.client_id = "c1".into();
    a.romm.device_id = Some("d1".into());
    a.romm.token = Some("t1".into());
    let script = Script::default();
    a.set_romm_jobs(Box::new(script.clone()));
    (d, a, script)
}

#[test]
fn saves_are_sent_from_the_shelf_at_once_then_every_five_minutes() {
    let (_d, mut a, script) = paired();
    advance(&mut a, 1);
    assert_eq!(script.passes(), 1);
    advance(&mut a, 299_000);
    assert_eq!(script.passes(), 1);
    advance(&mut a, 1_000);
    assert_eq!(script.passes(), 2);
}

#[test]
fn no_save_is_sent_in_a_game() {
    let (_d, mut a, script) = paired();
    a.apply(Action::Insert);
    assert!(a.seated_cart().is_some());
    advance(&mut a, 600_000);
    assert_eq!(script.passes(), 0);
}

/// The card has an older one: it is not the one to send.
#[test]
fn no_save_is_sent_while_the_card_refuses_one() {
    let (d, mut a, script) = paired();
    let saves = d.path().join("Saves");
    let _ = std::fs::remove_dir_all(&saves);
    std::fs::write(&saves, b"").unwrap();
    let job = Job {
        root: d.path().to_owned(),
        platform: Platform::Gba,
        core: Core::Mgba,
        stem: "Emerald".into(),
        sav: Some(vec![7; 32]),
        resume: Resume::Keep,
        verb: "test",
    };
    a.held_saves().write(job, &CardWrites::default());
    assert!(!a.held_saves().is_empty(), "the card took the save");
    advance(&mut a, 1);
    assert_eq!(script.passes(), 0);
}

/// What a core saved as it closed is still to be written, then being written: the card has the
/// one before it.
#[test]
fn no_save_is_sent_before_the_one_of_a_closed_core_is_on_the_card() {
    for (file, name) in [
        (CoreFile::Romset, "Saves/fbneo/Game.fs"),
        (CoreFile::MemoryCard, "Saves/NEOGEO/Game.mcr"),
    ] {
        let (d, mut a, script) = paired();
        a.core_save_left(file, "Game".into(), vec![7; 32]);
        advance(&mut a, 1);
        assert_eq!(script.passes(), 0, "still to be written");
        advance(&mut a, 1);
        assert_eq!(script.passes(), 0, "being written");
        a.finish_writes();
        assert_eq!(std::fs::read(d.path().join(name)).unwrap(), [7; 32]);
        advance(&mut a, 1);
        assert_eq!(script.passes(), 1);
    }
}

#[test]
fn status_says_where_the_saves_go() {
    let (_d, mut a, script) = paired();
    assert_eq!(a.romm_texts()[3], "Paired");
    script.say(&mut a, RommEvent::Saves(true));
    assert_eq!(a.romm_texts()[3], "Game saves go to the server");
    script.say(&mut a, RommEvent::Saves(false));
    assert_eq!(a.romm_texts()[3], "Pair again to send saves");
    // What stops the games is said first.
    script.say(&mut a, RommEvent::Note("Off".into()));
    assert_eq!(a.romm_texts()[3], "Off");
    script.say(&mut a, RommEvent::NoteCleared);
    assert_eq!(a.romm_texts()[3], "Pair again to send saves");
    script.say(&mut a, RommEvent::Unpaired);
    assert_eq!(a.romm_texts()[3], "Paired");
}

#[test]
fn a_save_that_came_is_announced() {
    let (_d, mut a, script) = paired();
    script.say(&mut a, RommEvent::SavesCame);
    assert_eq!(a.toast(), Some(Toast::SyncDone));
}

/// Before the game reads its save, not at the next look around.
#[test]
fn a_game_put_in_stops_the_saves_at_once() {
    let (_d, mut a, script) = paired();
    advance(&mut a, 1);
    a.apply(Action::Insert);
    assert_eq!(script.asked.lock().unwrap().last(), Some(&RommJob::Stop));
}
