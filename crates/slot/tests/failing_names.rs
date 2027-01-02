//! What the alarm says of the saves the card would not take, one after the other, of a card that
//! is out, and what Sync Now says while it waits for the card.

mod common;

use std::path::{Path, PathBuf};

use common::{app_booting_at, clocked, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::App;
use slot::held_saves::{Job, Resume};
use slot::save_shelter::Place;
use slot::server::Space;
use slot_input::{Action, Btn};
use slot_store::{Core, Platform};
use slot_ui::{QuickRow, Toast};

const OUT: (&str, &str) = ("", "card removed");

/// The console has no room left once a file says so, on whatever thread it is asked.
fn space(own: &Path) -> Space {
    let full = own.ancestors().any(|dir| dir.join("no-room").exists());
    Space { total: 64 << 20, free: if full { 0 } else { 32 << 20 }, largest: None }
}

/// Each on a console of its own, whose folder can be blocked alone.
fn platform(stem: &str) -> Platform {
    match stem {
        "Emerald" => Platform::Gba,
        "Ruby" => Platform::Gbc,
        "Zelda" => Platform::Gb,
        _ => Platform::Nes,
    }
}

fn job(root: &Path, platform: Platform, stem: &str, resume: Resume) -> Job {
    Job {
        root: root.to_owned(),
        platform,
        core: Core::Mgba,
        stem: stem.into(),
        sav: Some(vec![7; 32]),
        resume,
        verb: "test",
    }
}

/// A file where the folder should be: every write under it fails.
fn block(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_file(dir);
    std::fs::write(dir, b"").unwrap();
}

/// A card has a file the bare folder it is mounted on has not.
fn has_a_card(root: &Path) -> bool {
    root.join("a-card").exists()
}

/// A shelf, its card in, and a console with room to keep what the card refuses.
struct Shelf {
    d: tempfile::TempDir,
    own: tempfile::TempDir,
    a: App,
}

impl Shelf {
    fn new() -> Self {
        let (d, own) = (tmp_root_with_carts(&["Emerald", "Ruby"]), tempfile::tempdir().unwrap());
        clocked(d.path());
        std::fs::write(d.path().join("Config/wifi.conf"), b"network={}\n").unwrap();
        let mut conf = slot::sync::conf::SyncConf::load(d.path());
        conf.group = Some([7; 32]);
        conf.meet("feed0001", "Salon");
        conf.save(d.path()).unwrap();
        std::fs::write(d.path().join("a-card"), b"").unwrap();
        let (a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
        a.open_shelter(&Place {
            mounted: has_a_card,
            space,
            ..Place::sound(own.path().join("slot-saves"))
        });
        let mut shelf = Shelf { d, own, a };
        shelf.pass(1);
        assert!(!shelf.a.card_alarm(), "setup");
        shelf
    }

    fn saves(&self, platform: Platform) -> PathBuf {
        self.d.path().join("Saves").join(platform.dir_name())
    }

    fn refuse(&self, stem: &str, resume: Resume) {
        self.refuse_on(platform(stem), stem, resume);
    }

    fn refuse_on(&self, platform: Platform, stem: &str, resume: Resume) {
        block(&self.saves(platform));
        if let Resume::Write(_) = resume {
            block(&self.d.path().join("States").join(platform.dir_name()));
        }
        let job = job(self.d.path(), platform, stem, resume);
        assert!(!self.a.held_saves().write(job, self.a.card_writes()).ok, "setup: {stem} landed");
    }

    /// The card takes it after all, at once.
    fn take(&self, stem: &str) {
        let saves = self.saves(platform(stem));
        std::fs::remove_file(&saves).unwrap();
        self.a.held_saves().retry(self.a.card_writes());
        assert!(saves.join(format!("{stem}.sav")).is_file(), "setup: {stem} did not land");
    }

    fn fill(&self) {
        std::fs::write(self.own.path().join("no-room"), b"").unwrap();
    }

    fn pull_out(&self) {
        std::fs::remove_file(self.d.path().join("a-card")).unwrap();
    }

    fn put_back(&self) {
        std::fs::write(self.d.path().join("a-card"), b"").unwrap();
    }

    /// `secs` more on the clock the app is given, the writes on their threads waited for.
    fn pass(&mut self, secs: u64) {
        for _ in 0..secs {
            let now = self.a.now();
            self.a.tick_ms(now + 1_000);
            self.a.finish_writes();
        }
    }

    fn said(&self) -> Option<(String, &'static str)> {
        self.a.failing_save()
    }

    fn name(&self) -> String {
        self.said().expect("nothing is named").0
    }

    /// What is named over `secs`, each with the seconds it stays.
    fn turns(&mut self, secs: u64) -> Vec<(String, u64)> {
        let mut turns: Vec<(String, u64)> = Vec::new();
        for _ in 0..secs {
            self.pass(1);
            let name = self.name();
            match turns.last_mut().filter(|(last, _)| *last == name) {
                Some((_, stayed)) => *stayed += 1,
                None => turns.push((name, 1)),
            }
        }
        turns
    }

    fn sync_now(&mut self) -> Option<Toast> {
        common::connect(&mut self.a);
        self.a.apply(Action::QuickMenu);
        let mut path = vec![QuickRow::SyncNow];
        while let Some(parent) = path.last().and_then(|r| r.parent()) {
            path.push(parent);
        }
        for (depth, step) in path.iter().rev().enumerate() {
            if depth > 0 {
                self.press(Btn::A);
            }
            for _ in 0..step.position(&self.a.hidden_rows()) {
                self.press(Btn::Down);
            }
        }
        assert_eq!(self.a.quick_menu(), Some(QuickRow::SyncNow), "setup");
        self.press(Btn::A);
        self.a.toast()
    }

    fn press(&mut self, btn: Btn) {
        self.a.apply(Action::GbaDown(btn));
        self.a.apply(Action::GbaUp(btn));
    }
}

#[test]
fn every_refused_save_is_named() {
    let mut s = Shelf::new();
    s.refuse("Emerald", Resume::Keep);
    s.refuse("Ruby", Resume::Keep);
    let mut named: Vec<_> = s.turns(60).into_iter().map(|(name, _)| name).collect();
    named.sort();
    named.dedup();
    assert_eq!(named, ["Emerald.sav", "Ruby.sav"], "named in a minute");
}

/// The last refused first, the resume state after the saves, then all over again: the tries of
/// every ten seconds change nothing of it.
#[test]
fn three_games_and_a_resume_state_are_named_four_seconds_each() {
    let mut s = Shelf::new();
    s.refuse("Emerald", Resume::Write(vec![3; 64]));
    s.refuse("Ruby", Resume::Keep);
    s.refuse("Zelda", Resume::Keep);
    let turns = s.turns(40);
    let order = ["Zelda.sav", "Ruby.sav", "Emerald.sav", "Emerald.state"];
    for (i, (name, stayed)) in turns.iter().enumerate() {
        assert_eq!(name, order[i % 4], "{turns:?}");
        assert!(*stayed == 4 || i + 1 == turns.len(), "{turns:?}");
    }
    assert_eq!(turns.len(), 10, "{turns:?}");
}

#[test]
fn a_save_alone_stays_named() {
    let mut s = Shelf::new();
    s.refuse("Emerald", Resume::Keep);
    assert_eq!(s.turns(30), [("Emerald.sav".to_owned(), 30)]);
}

#[test]
fn a_name_that_goes_while_it_is_shown_leaves_its_place_to_the_next() {
    let mut s = Shelf::new();
    for stem in ["Emerald", "Ruby", "Zelda"] {
        s.refuse(stem, Resume::Keep);
    }
    s.pass(5);
    assert_eq!(s.name(), "Ruby.sav");
    s.take("Ruby");
    assert_eq!(s.name(), "Emerald.sav", "before the next frame");
    let turns = s.turns(9);
    let turns: Vec<_> = turns.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    assert_eq!(turns, [("Emerald.sav", 4), ("Zelda.sav", 4), ("Emerald.sav", 1)]);
}

#[test]
fn the_last_name_of_the_round_gone_the_round_starts_again() {
    let mut s = Shelf::new();
    for stem in ["Emerald", "Ruby"] {
        s.refuse(stem, Resume::Keep);
    }
    s.pass(5);
    assert_eq!(s.name(), "Emerald.sav");
    s.take("Emerald");
    assert_eq!(s.name(), "Ruby.sav");
    s.take("Ruby");
    assert_eq!(s.said(), None);
    s.pass(1);
    assert!(!s.a.card_alarm());
}

#[test]
fn another_name_that_goes_or_comes_does_not_cut_the_one_shown_short() {
    for goes in [true, false] {
        let mut s = Shelf::new();
        for stem in ["Emerald", "Ruby", "Zelda"] {
            s.refuse(stem, Resume::Keep);
        }
        s.pass(6);
        assert_eq!(s.name(), "Ruby.sav");
        match goes {
            true => s.take("Zelda"),
            false => s.refuse("Fusion", Resume::Keep),
        }
        let turns = s.turns(4);
        let turns: Vec<_> = turns.iter().map(|(n, s)| (n.as_str(), *s)).collect();
        assert_eq!(turns, [("Ruby.sav", 2), ("Emerald.sav", 2)], "goes: {goes}");
    }
}

/// The same game on two consoles is one name.
#[test]
fn a_name_is_said_once_a_round() {
    let mut s = Shelf::new();
    s.refuse("Ruby", Resume::Keep);
    s.refuse("Emerald", Resume::Keep);
    s.refuse_on(Platform::Snes, "Emerald", Resume::Keep);
    let turns = s.turns(12);
    let turns: Vec<_> = turns.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    assert_eq!(turns, [("Emerald.sav", 4), ("Ruby.sav", 4), ("Emerald.sav", 4)]);
}

/// With no room left in the console, those only in memory: the others can wait.
#[test]
fn dont_turn_off_goes_before_every_other_name() {
    let mut s = Shelf::new();
    s.refuse("Zelda", Resume::Keep);
    s.pass(1);
    assert_ne!(s.said().unwrap().1, "don't turn off", "setup");
    s.fill();
    s.refuse("Emerald", Resume::Keep);
    assert_eq!(s.said(), Some(("Emerald.sav".into(), "don't turn off")), "before the next frame");
    s.refuse("Ruby", Resume::Keep);
    let mut named = std::collections::BTreeSet::new();
    for _ in 0..30 {
        s.pass(1);
        named.insert(s.said().unwrap());
    }
    let named: Vec<_> = named.iter().map(|(n, c)| (n.as_str(), *c)).collect();
    assert_eq!(named, [("Emerald.sav", "don't turn off"), ("Ruby.sav", "don't turn off")]);
    // A card pulled out does not cover it.
    s.pull_out();
    s.pass(3);
    assert_eq!(s.said().unwrap().1, "don't turn off");
}

/// A save of an earlier run is lost already: this one is not.
#[test]
fn dont_turn_off_goes_before_a_save_that_is_missing() {
    let mut s = Shelf::new();
    let place = |s: &Shelf| Place { space, ..Place::sound(s.own.path().join("slot-saves")) };
    s.refuse("Emerald", Resume::Keep);
    s.fill();
    let newer = job(s.d.path(), Platform::Gba, "Emerald", Resume::Keep);
    let newer = Job { sav: Some(vec![9; 32]), ..newer };
    s.a.held_saves().write(newer, s.a.card_writes());
    assert!(s.a.held_saves().exposed(), "setup");
    std::fs::remove_file(s.saves(Platform::Gba)).unwrap();
    s.a = app_booting_at(s.d.path(), CLOCK_IS_SET).0;
    let place = place(&s);
    s.a.open_shelter(&place);
    assert!(s.a.held_saves().missing().is_some(), "setup: nothing is missing");
    s.refuse("Ruby", Resume::Keep);
    assert!(s.a.held_saves().exposed(), "setup");
    s.pass(20);
    assert_eq!(s.said(), Some(("Ruby.sav".into(), "don't turn off")));
    assert_eq!(s.a.alarm_toast(), Some(Toast::CardUnwritable));
    assert!(s.a.held_saves().missing().is_some(), "let go of without being said");
    s.take("Ruby");
    s.pass(1);
    assert_eq!(s.a.alarm_toast(), Some(Toast::SaveMissing));
    assert_eq!(s.name(), "Emerald.sav");
    s.pass(16);
    assert!(!s.a.card_alarm(), "said once");
}

#[test]
fn a_card_pulled_out_on_the_shelf_is_said_within_two_seconds() {
    let mut s = Shelf::new();
    s.pull_out();
    s.pass(2);
    assert!(s.a.card_alarm(), "nothing is said");
    assert_eq!(s.a.alarm_toast(), Some(Toast::CardUnwritable));
    assert_eq!(s.said(), Some((OUT.0.into(), OUT.1)));
    s.pass(20);
    assert!(s.a.card_alarm(), "it stopped");
    s.put_back();
    s.pass(2);
    assert!(!s.a.card_alarm(), "the card is back");
    assert_eq!(s.said(), None);
}

#[test]
fn a_card_out_leaves_the_line_to_the_saves_it_does_not_take() {
    let mut s = Shelf::new();
    s.refuse("Emerald", Resume::Keep);
    s.pull_out();
    for _ in 0..12 {
        s.pass(1);
        assert_eq!(s.name(), "Emerald.sav");
    }
    assert_eq!(s.said().unwrap().1, OUT.1, "tried again meanwhile");
}

#[test]
fn a_sync_that_waits_for_the_card_says_so() {
    let mut s = Shelf::new();
    s.refuse("Emerald", Resume::Keep);
    let said = s.sync_now().expect("nothing said");
    assert_eq!(said.text(), "Sync waits for the card");
    assert_eq!(said.icon(), None, "it did not fail");
}

#[test]
fn a_sync_with_every_save_on_the_card_does_not_wait() {
    let mut s = Shelf::new();
    assert_eq!(s.sync_now(), None);
}

/// A game and its patched version are two games: each has its own save.
#[test]
fn a_patched_version_is_named_apart_from_its_original() {
    let mut s = Shelf::new();
    s.fill();
    for stem in ["Slug (World)", "Slug (World) [FR v1]"] {
        s.refuse(stem, Resume::Keep);
    }
    let mut said: Vec<_> = s.turns(8).into_iter().map(|(name, _)| name).collect();
    said.sort();
    said.dedup();
    assert_eq!(said, ["Slug [FR v1].sav", "Slug.sav"]);
}
