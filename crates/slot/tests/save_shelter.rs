//! What the card would not take waits off the card: it outlives a power off and a pulled card,
//! and never goes over a newer save.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use common::tmp_root_with_carts;
use slot::app::Phase;
use slot::audio::StubSink;
use slot::card_here::Serial;
use slot::card_log::CardWrites;
use slot::held_saves::{HeldSaves, Job, Resume};
use slot::persist::{self, Snapshot};
use slot::save_shelter::{mounted_from, mounted_in, Place, Shelter};
use slot::server::Space;
use slot::session::Session;
use slot_input::Action;
use slot_store::{Core, Platform, StateRing};
use slot_ui::Toast;

const GBA: Platform = Platform::Gba;

/// A card and the shelter of the console it is in.
struct Console {
    card: tempfile::TempDir,
    own: tempfile::TempDir,
}

type Run = (HeldSaves, CardWrites);

impl Console {
    fn new() -> Self {
        let card = tempfile::tempdir().unwrap();
        slot::root::ensure(card.path());
        let own = tempfile::tempdir().unwrap();
        Console { card, own }
    }

    fn root(&self) -> &Path {
        self.card.path()
    }

    fn place(&self) -> Place {
        Place {
            serial: numbered,
            ..Place::sound(self.own.path().join("slot-saves"))
        }
    }

    /// Made up: a card has none until then.
    fn number(&self, digit: char) {
        std::fs::write(self.root().join("number"), String::from(digit).repeat(32)).unwrap();
    }

    fn boot(&self) -> Run {
        boot(&self.place(), self.root())
    }

    fn files(&self) -> Vec<PathBuf> {
        self.files_as("save")
    }

    /// The states still to be copied.
    fn words(&self) -> Vec<PathBuf> {
        self.files_as("unseen")
    }

    fn files_as(&self, ext: &str) -> Vec<PathBuf> {
        std::fs::read_dir(self.place().dir).map_or(Vec::new(), |d| {
            d.map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|e| e == ext))
                .collect()
        })
    }
}

fn numbered(root: &Path) -> Option<Serial> {
    Serial::of(&std::fs::read_to_string(root.join("number")).ok()?)
}

fn boot(place: &Place, root: &Path) -> Run {
    let (held, card) = Run::default();
    held.open_shelter(place, root, &card);
    (held, card)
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

/// Its save can be read, and nothing written: the copy a blank one wants has no room.
fn refuse(root: &Path) -> Vec<u8> {
    let good: Vec<u8> = (0..1024u32).map(|i| (i % 251) as u8).collect();
    send(root, &good);
    std::fs::write(root.join("Backups"), b"").unwrap();
    good
}

fn job(root: &Path, stem: &str, sav: &[u8], resume: Resume) -> Job {
    Job {
        root: root.to_owned(),
        platform: GBA,
        core: Core::Mgba,
        stem: stem.to_owned(),
        sav: Some(sav.to_vec()),
        resume,
        verb: "test",
    }
}

fn send(root: &Path, sav: &[u8]) {
    std::fs::create_dir_all(root.join("Saves/GBA")).unwrap();
    std::fs::write(root.join("Saves/GBA/Emerald.sav"), sav).unwrap();
}

fn sav(root: &Path) -> Option<Vec<u8>> {
    persist::read_sav(root, GBA, "Emerald").unwrap()
}

fn resume(root: &Path) -> Option<Vec<u8>> {
    persist::read_resume(root, GBA, Core::Mgba, "Emerald").unwrap()
}

/// Every copy in `Backups/saves`.
fn kept(root: &Path) -> Vec<Vec<u8>> {
    let secs = UNIX_EPOCH.elapsed().unwrap().as_secs();
    let day = slot::sync::files::day(secs);
    let dir = root.join("Backups/saves").join(day).join("Saves/GBA");
    std::fs::read_dir(dir).map_or(Vec::new(), |d| {
        d.map(|e| std::fs::read(e.unwrap().path()).unwrap())
            .collect()
    })
}

#[test]
fn a_power_off_does_not_lose_what_the_card_refused() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    block(c.root(), "States");
    let state = Resume::Write(vec![3; 64]);
    held.write(job(c.root(), "Emerald", &[7; 32], state), &card);
    drop(held);
    // Still refused at the next start: said again, and what the game starts from.
    let (held, card) = c.boot();
    assert!(card.failing());
    assert_eq!(held.failing().unwrap().0, "Emerald.sav");
    assert_ne!(held.failing().unwrap().1, "don't turn off");
    assert_eq!(held.sav(GBA, "Emerald", &card), Some(vec![7; 32]));
    let state = held.resume(GBA, Core::Mgba, "Emerald", &card);
    assert_eq!(state, Some(vec![3; 64]));
    drop(held);
    unblock(c.root(), "Saves");
    unblock(c.root(), "States");
    let (held, card) = c.boot();
    assert_eq!(sav(c.root()), Some(vec![7; 32]));
    assert_eq!(resume(c.root()), Some(vec![3; 64]));
    assert!(held.is_empty() && !card.failing());
    assert!(c.files().is_empty(), "left behind once on the card");
}

#[test]
fn a_newer_save_on_the_card_is_never_written_over() {
    for there in [Some([9; 32]), None] {
        let c = Console::new();
        let (held, card) = c.boot();
        refuse(c.root());
        held.write(job(c.root(), "Emerald", &[0; 1024], Resume::Keep), &card);
        assert_eq!(c.files().len(), 1);
        drop(held);
        // Played on elsewhere, or taken away on a computer.
        match there {
            Some(newer) => send(c.root(), &newer),
            None => std::fs::remove_file(c.root().join("Saves/GBA/Emerald.sav")).unwrap(),
        }
        unblock(c.root(), "Backups");
        let (held, card) = c.boot();
        assert_eq!(sav(c.root()), there.map(|s| s.to_vec()));
        assert_eq!(kept(c.root()), vec![vec![0; 1024]]);
        assert!(held.is_empty() && !card.failing());
        assert!(c.files().is_empty());
    }
}

/// Refused by a card that could not be read: nothing says the one there now is older.
#[test]
fn a_save_of_unknown_age_does_not_go_over_the_cards() {
    let c = Console::new();
    let (held, card) = c.boot();
    let path = c.root().join("Saves/GBA/Emerald.sav");
    std::fs::create_dir_all(path.join("bad")).unwrap();
    std::fs::write(c.root().join("Backups"), b"").unwrap();
    held.write(job(c.root(), "Emerald", &[2; 32], Resume::Keep), &card);
    drop(held);
    std::fs::remove_dir_all(&path).unwrap();
    send(c.root(), &[5; 32]);
    // Its copy is refused too: it waits, and so does its file.
    let (held, card) = c.boot();
    assert!(card.failing());
    assert_eq!(c.files().len(), 1);
    drop(held);
    unblock(c.root(), "Backups");
    let (held, _) = c.boot();
    assert!(held.is_empty());
    assert_eq!(sav(c.root()), Some(vec![5; 32]));
    assert_eq!(kept(c.root()), vec![vec![2; 32]]);
}

/// The folder it is mounted on is still there, empty: its save was not deleted.
#[test]
fn a_card_pulled_out_and_put_back_gets_the_save() {
    for power_off in [false, true] {
        let c = Console::new();
        let (held, card) = c.boot();
        held.write(job(c.root(), "Emerald", &[5; 32], Resume::Keep), &card);
        let (saves, away) = (c.root().join("Saves"), c.root().join("away"));
        std::fs::rename(&saves, &away).unwrap();
        // Refused the way a missing card does, whatever the system calls it.
        std::fs::write(&saves, b"").unwrap();
        held.write(job(c.root(), "Emerald", &[6; 32], Resume::Keep), &card);
        assert!(card.failing());
        std::fs::remove_file(&saves).unwrap();
        let (held, card) = match power_off {
            true => {
                std::fs::rename(&away, &saves).unwrap();
                c.boot()
            }
            false => {
                assert_eq!(held.sav(GBA, "Emerald", &card), Some(vec![6; 32]));
                std::fs::rename(&away, &saves).unwrap();
                (held, card)
            }
        };
        assert!(held.retry(&card));
        assert_eq!(sav(c.root()), Some(vec![6; 32]), "power off: {power_off}");
        assert!(kept(c.root()).is_empty());
    }
}

/// Cut between the save landing and its file going away.
#[test]
fn a_save_that_landed_just_before_the_cut_is_not_copied() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    drop(held);
    unblock(c.root(), "Saves");
    send(c.root(), &[7; 32]);
    let (held, _) = c.boot();
    assert!(held.is_empty() && c.files().is_empty());
    assert_eq!(sav(c.root()), Some(vec![7; 32]));
    assert!(kept(c.root()).is_empty());
}

/// On a core whose states hold the save, the old resume state would undo it.
#[test]
fn a_save_taken_back_is_not_undone_by_the_cards_resume_state() {
    let c = Console::new();
    let (held, card) = c.boot();
    refuse(c.root());
    let ring = StateRing::new(c.root(), GBA, Core::Mgba, "Emerald");
    ring.write_resume(b"old").unwrap();
    held.write(job(c.root(), "Emerald", &[0; 1024], Resume::Keep), &card);
    assert!(ring.has_resume());
    drop(held);
    unblock(c.root(), "Backups");
    let (held, _) = c.boot();
    assert!(held.is_empty());
    assert_eq!(sav(c.root()), Some(vec![0; 1024]));
    assert!(!ring.has_resume());
}

/// The internal memory wears: a retry every ten seconds must not write to it.
#[test]
fn nothing_is_written_until_the_save_changes() {
    let c = Console::new();
    let (held, card) = c.boot();
    assert!(!c.place().dir.exists(), "written to with nothing to keep");
    held.write(job(c.root(), "Emerald", &[1; 32], Resume::Keep), &card);
    assert!(!c.place().dir.exists(), "the card took it");
    block(c.root(), "Saves");
    let write = |v: u8| held.write(job(c.root(), "Emerald", &[v; 32], Resume::Keep), &card);
    write(7);
    let [file] = &c.files()[..] else {
        panic!("{:?}", c.files());
    };
    let old = UNIX_EPOCH + Duration::from_secs(1_000_000);
    let f = std::fs::File::options().write(true).open(file).unwrap();
    f.set_modified(old).unwrap();
    drop(f);
    let modified = || std::fs::metadata(file).unwrap().modified().unwrap();
    for _ in 0..5 {
        held.retry(&card);
        write(7);
    }
    assert_eq!(modified(), old, "written again for the same save");
    write(8);
    assert_ne!(modified(), old);
    assert_eq!(c.files().len(), 1, "the one before was left");
}

#[test]
fn a_shelter_that_takes_nothing_says_not_to_turn_off() {
    let refused = |c: &Console, place: &Place, sav: &[u8]| {
        let (held, card) = boot(place, c.root());
        block(c.root(), "Saves");
        held.write(job(c.root(), "Emerald", sav, Resume::Keep), &card);
        let said = held.failing().unwrap();
        assert_eq!(said, ("Emerald.sav".to_owned(), "don't turn off"));
        assert!(card.failing());
    };
    let c = Console::new();
    std::fs::write(c.place().dir, b"").unwrap();
    refused(&c, &c.place(), &[7; 32]);
    // Past its size.
    let c = Console::new();
    refused(&c, &c.place(), &vec![7; 17 << 20]);
    // In memory: gone with the power.
    let c = Console::new();
    let lasting = false;
    refused(
        &c,
        &Place {
            lasting,
            ..c.place()
        },
        &[7; 32],
    );
    // A card that cannot be told from another.
    let c = Console::new();
    block(c.root(), "Config");
    refused(&c, &c.place(), &[7; 32]);
}

#[test]
fn resume_states_leave_room_for_a_save() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "States");
    for stem in ["A", "B", "C"] {
        let state = Resume::Write(vec![3; 5 << 20]);
        held.write(job(c.root(), stem, &[1; 32], state), &card);
    }
    assert_eq!(c.files().len(), 2, "over the size left to them");
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 2 << 20], Resume::Keep), &card);
    let said = held.failing().unwrap();
    assert_eq!(said, ("C.state".to_owned(), "don't turn off"));
    assert_eq!(c.files().len(), 3);
}

#[test]
fn a_damaged_copy_is_said_and_costs_no_other() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    let file = c.files().remove(0);
    held.write(job(c.root(), "Ruby", &[8; 32], Resume::Keep), &card);
    drop(held);
    let mut bytes = std::fs::read(&file).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::write(&file, bytes).unwrap();
    unblock(c.root(), "Saves");
    let (held, card) = c.boot();
    assert_eq!(sav(c.root()), None, "a damaged save landed");
    let ruby = persist::read_sav(c.root(), GBA, "Ruby").unwrap();
    assert_eq!(ruby, Some(vec![8; 32]));
    assert!(!card.failing(), "nothing is wrong with the card");
    let said = held.missing().unwrap();
    assert_eq!(said.file.as_deref(), Some("Emerald.sav"));
    assert_eq!(said.cause, "copy unreadable");
    let (held, _) = c.boot();
    assert!(held.missing().is_none(), "said again at every start");
}

/// Another card has a game of the same name: it is not the one that refused the save.
#[test]
fn a_save_waits_for_its_own_card() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    drop(held);
    let other = Console::new();
    for _ in 0..2 {
        let (held, card) = boot(&c.place(), other.root());
        assert!(held.is_empty() && !card.failing());
        assert_eq!(sav(other.root()), None);
        // In case the first card never comes back.
        assert_eq!(kept(other.root()), vec![vec![7; 32]]);
    }
    unblock(c.root(), "Saves");
    // As every start makes it: a card without that folder passes for one pulled out.
    std::fs::create_dir(c.root().join("Saves")).unwrap();
    let (held, _) = c.boot();
    assert!(held.is_empty() && c.files().is_empty());
    assert_eq!(sav(c.root()), Some(vec![7; 32]));
}

fn until(s: &mut Session, what: &str, done: impl Fn(&Session) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(s) {
        assert!(Instant::now() < end, "{what}: {:?}", s.app().phase());
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A game whose files never landed stays in the slot: it comes back before anything is asked.
#[test]
fn the_game_left_in_the_slot_starts_from_the_sheltered_save() {
    let d = tmp_root_with_carts(&["Emerald", "Zzz"]);
    let own = tempfile::tempdir().unwrap();
    let start = || {
        let dir = own.path().join("slot-saves");
        let place = Place::sound(dir);
        Session::boot_sheltered(d.path().to_owned(), Box::new(StubSink::new()), Some(place))
    };
    let ready = |s: &Session| matches!(s.app().phase(), Phase::Playing { .. });
    persist::write_sav(d.path(), GBA, "Emerald", &[5; 8192]).unwrap();
    common::clocked(d.path());
    let mut s = start();
    s.app_mut().apply(Action::Insert);
    until(&mut s, "never played", ready);
    block(d.path(), "Saves");
    s.app_mut().apply(Action::Eject);
    s.app_mut().settle_saves();
    drop(s);
    let mut s = start();
    until(&mut s, "never came back", ready);
    let game = s.emu().unwrap().snapshot();
    assert_eq!(game.save_ram(), Some(vec![5; 8192]));
    assert!(s.app().card_alarm());
}

/// The save was there before any of the starts: only the console went on from it.
#[test]
fn a_save_made_from_a_sheltered_one_is_not_older_than_the_cards() {
    let c = Console::new();
    let (held, card) = c.boot();
    held.write(job(c.root(), "Emerald", &[5; 32], Resume::Keep), &card);
    let (saves, away) = (c.root().join("Saves"), c.root().join("away"));
    std::fs::rename(&saves, &away).unwrap();
    std::fs::write(&saves, b"").unwrap();
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    drop(held);
    // The card still gives nothing: the game goes on from the sheltered save.
    let (held, card) = c.boot();
    held.write(job(c.root(), "Emerald", &[8; 32], Resume::Keep), &card);
    drop(held);
    std::fs::remove_file(&saves).unwrap();
    std::fs::rename(&away, &saves).unwrap();
    c.boot();
    assert_eq!(sav(c.root()), Some(vec![8; 32]));
    assert!(kept(c.root()).is_empty());
}

#[test]
fn the_alarm_names_what_is_not_safe_before_what_is() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    let huge = vec![7; 17 << 20];
    held.write(job(c.root(), "Emerald", &huge, Resume::Keep), &card);
    held.write(job(c.root(), "Ruby", &[8; 32], Resume::Keep), &card);
    let said = held.failing().unwrap();
    assert_eq!(said, ("Emerald.sav".to_owned(), "don't turn off"));
}

/// Cut once the save was back on the card, before its resume state was: whichever is read first.
#[test]
fn a_resume_state_outlives_a_cut_after_its_save_landed() {
    // Their files are named by a hash: enough games for both orders.
    for stem in ["A", "B", "C", "D", "E", "F", "G", "H"] {
        let c = Console::new();
        let (held, card) = c.boot();
        block(c.root(), "Saves");
        block(c.root(), "States");
        let state = Resume::Write(vec![3; 64]);
        held.write(job(c.root(), stem, &[7; 32], state), &card);
        drop(held);
        unblock(c.root(), "Saves");
        unblock(c.root(), "States");
        persist::write_sav(c.root(), GBA, stem, &[7; 32]).unwrap();
        c.boot();
        let landed = persist::read_resume(c.root(), GBA, Core::Mgba, stem).unwrap();
        assert_eq!(landed, Some(vec![3; 64]), "{stem}");
    }
}

fn resume_copies(root: &Path) -> Vec<Vec<u8>> {
    let file = "States/GBA/mgba/Emerald/resume.state";
    let days = std::fs::read_dir(root.join("Backups/saves")).unwrap();
    let copies = days.map(|day| std::fs::read(day.unwrap().path().join(file)).unwrap());
    copies.collect()
}

/// Turned off with a resume state still waiting, the card then given another by a computer.
#[test]
fn a_resume_state_put_there_while_off_is_not_written_over() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "States");
    let state = Resume::Write(vec![3; 64]);
    held.write(job(c.root(), "Emerald", &[7; 32], state), &card);
    drop(held);
    unblock(c.root(), "States");
    persist::write_resume(c.root(), GBA, Core::Mgba, "Emerald", &[4; 64]).unwrap();
    let (held, _) = c.boot();
    assert!(held.is_empty());
    assert_eq!(resume(c.root()), Some(vec![4; 64]));
    assert_eq!(resume_copies(c.root()), [vec![3; 64]]);
}

/// A resume state that gave way and could not be copied waits off the card, as one.
#[test]
fn a_resume_state_still_to_be_copied_outlives_a_power_off() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "States");
    let state = Resume::Write(vec![3; 64]);
    held.write(job(c.root(), "Emerald", &[7; 32], state), &card);
    unblock(c.root(), "States");
    persist::write_resume(c.root(), GBA, Core::Mgba, "Emerald", &[4; 64]).unwrap();
    block(c.root(), "Backups");
    assert!(!held.retry(&card));
    drop(held);
    unblock(c.root(), "Backups");
    let (held, _) = c.boot();
    assert!(held.is_empty());
    assert_eq!(resume(c.root()), Some(vec![4; 64]));
    assert_eq!(sav(c.root()), Some(vec![7; 32]));
    assert_eq!(resume_copies(c.root()), [vec![3; 64]]);
}

/// Refused for want of a copy of the card's, its save landed: still the newest after a cut.
#[test]
fn a_resume_state_waiting_for_a_copy_is_the_newest_after_a_power_off() {
    let c = Console::new();
    let (held, card) = c.boot();
    // Neither written nor set aside: what the card has is not known.
    for refused in ["resume.state/old", "resume-before.state/old"] {
        let dir = c.root().join("States/GBA/mgba/Emerald");
        std::fs::create_dir_all(dir.join(refused)).unwrap();
    }
    let state = |v: u8| Resume::Write(vec![v; 64]);
    held.write(job(c.root(), "Emerald", &[7; 32], state(1)), &card);
    for state in std::fs::read_dir(c.root().join("States/GBA/mgba/Emerald")).unwrap() {
        std::fs::remove_dir_all(state.unwrap().path()).unwrap();
    }
    persist::write_resume(c.root(), GBA, Core::Mgba, "Emerald", &[2; 64]).unwrap();
    block(c.root(), "Backups");
    held.write(job(c.root(), "Emerald", &[8; 32], state(3)), &card);
    assert_eq!(sav(c.root()), Some(vec![8; 32]));
    drop(held);
    let (held, card) = c.boot();
    let newest = held.resume(GBA, Core::Mgba, "Emerald", &card);
    assert_eq!(newest, Some(vec![3; 64]));
    drop(held);
    unblock(c.root(), "Backups");
    let (held, _) = c.boot();
    assert!(held.is_empty());
    assert_eq!(resume(c.root()), Some(vec![3; 64]));
    assert_eq!(resume_copies(c.root()), [vec![2; 64]]);
}

/// What broke the card's file system took its identity too.
#[test]
fn a_card_that_lost_its_identity_is_known_by_its_number() {
    let c = Console::new();
    c.number('a');
    let (held, card) = c.boot();
    refuse(c.root());
    held.write(job(c.root(), "Emerald", &[0; 1024], Resume::Keep), &card);
    drop(held);
    for gone in ["", "\u{fffd}zz"] {
        std::fs::write(c.root().join("Config/card-id.txt"), gone).unwrap();
        let (held, card) = c.boot();
        assert!(card.failing());
        assert_eq!(held.sav(GBA, "Emerald", &card), Some(vec![0; 1024]));
        assert_eq!(c.files().len(), 1);
    }
    unblock(c.root(), "Backups");
    c.boot();
    assert_eq!(sav(c.root()), Some(vec![0; 1024]));
    assert!(c.files().is_empty());
}

#[test]
fn a_card_that_never_comes_back_does_not_keep_the_room() {
    let dead = Console::new();
    let (held, card) = dead.boot();
    block(dead.root(), "States");
    block(dead.root(), "Saves");
    let state = || Resume::Write(vec![3; 6 << 20]);
    held.write(job(dead.root(), "A", &[1; 3 << 20], state()), &card);
    held.write(job(dead.root(), "B", &[1; 32], state()), &card);
    assert_eq!(dead.files().len(), 4);
    drop(held);
    let new = Console::new();
    let (held, card) = boot(&dead.place(), new.root());
    block(new.root(), "States");
    block(new.root(), "Saves");
    held.write(job(new.root(), "Ruby", &[8; 5 << 20], state()), &card);
    assert_ne!(held.failing().unwrap().1, "don't turn off");
    // The saves it is owed only go once this card has a copy, and only for want of room.
    drop(held);
    unblock(new.root(), "Saves");
    let copies = kept(new.root());
    assert!(copies.contains(&vec![1; 32]) && copies.contains(&vec![1; 3 << 20]));
}

/// The internal memory turned read only: what it still holds must not fill the card.
#[test]
fn a_copy_already_made_is_not_made_again_at_every_start() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    drop(held);
    let file = c.files().remove(0);
    let bytes = std::fs::read(&file).unwrap();
    unblock(c.root(), "Saves");
    send(c.root(), &[9; 32]);
    for _ in 0..3 {
        std::fs::write(&file, &bytes).unwrap();
        c.boot();
    }
    assert_eq!(kept(c.root()), vec![vec![7; 32]]);
    assert_eq!(sav(c.root()), Some(vec![9; 32]));
}

/// Its bytes may read again one day: the next save refused must not take its place.
#[test]
fn a_copy_that_cannot_be_read_is_not_written_over() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    drop(held);
    // Neither read nor replaced, only renamed.
    let file = c.files().remove(0);
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(file.join("sector")).unwrap();
    let (held, card) = c.boot();
    held.write(job(c.root(), "Emerald", &[8; 32], Resume::Keep), &card);
    assert_ne!(held.failing().unwrap().1, "don't turn off");
    let all = std::fs::read_dir(c.place().dir).unwrap();
    let dirs = all.filter(|e| e.as_ref().unwrap().path().join("sector").exists());
    assert_eq!(dirs.count(), 1);
}

/// The mount point left bare takes writes too: that is not the card having them.
#[test]
fn a_save_written_where_the_card_was_stays_sheltered() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    unblock(c.root(), "Saves");
    let (id, away) = (c.root().join("Config/card-id.txt"), c.own.path().join("id"));
    std::fs::rename(&id, &away).unwrap();
    assert!(!held.retry(&card));
    assert_eq!(sav(c.root()), None, "written where the card was");
    assert_eq!(c.files().len(), 1);
    std::fs::rename(&away, &id).unwrap();
    drop(held);
    c.boot();
    assert_eq!(sav(c.root()), Some(vec![7; 32]));
}

/// Its save goes to `Backups/saves` for want of anything better: that is said, once.
#[test]
fn a_card_seen_for_the_first_time_says_what_it_was_given() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    drop(held);
    unblock(c.root(), "Saves");
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    let (held, _) = c.boot();
    let said = held.missing().unwrap();
    assert_eq!(said.file.as_deref(), Some("Emerald.sav"));
    assert_eq!(said.cause, "in Backups/saves");
    assert_eq!(kept(c.root()), vec![vec![7; 32]]);
    let (held, _) = c.boot();
    assert!(held.missing().is_none());
}

/// The card is fine: the alarm must not say that it cannot be written, nor stay.
#[test]
fn a_missing_save_has_its_own_words_for_a_while() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let own = tempfile::tempdir().unwrap();
    std::fs::write(own.path().join("a.save"), b"slot-save 1 cut").unwrap();
    common::clocked(d.path());
    let dir = own.path().to_owned();
    let place = Place::sound(dir);
    let sink = Box::new(StubSink::new());
    let mut s = Session::boot_sheltered(d.path().to_owned(), sink, Some(place));
    let a = s.app_mut();
    a.tick_ms(20_000);
    assert_eq!(a.alarm_toast(), Some(Toast::SaveMissing));
    assert_eq!(a.failing_save(), None, "it names no file");
    a.tick_ms(34_000);
    assert!(a.card_alarm());
    a.tick_ms(35_000);
    a.tick_ms(35_020);
    assert!(!a.card_alarm());
}

/// A repair ends in a restart: the only copy of the save would go with it.
#[test]
fn a_save_only_in_memory_does_not_ask_for_a_repair() {
    for sheltered in [true, false] {
        let card = tmp_root_with_carts(&["Emerald"]);
        let own = tempfile::tempdir().unwrap();
        let c = Console { card, own };
        let (mut a, read_only) = common::app_playing_with_card(c.root(), "Emerald");
        if !sheltered {
            std::fs::write(c.place().dir, b"").unwrap();
        }
        a.open_shelter(&c.place());
        block(c.root(), "Saves");
        block(c.root(), "States");
        read_only.store(true, std::sync::atomic::Ordering::Relaxed);
        a.flush_resume();
        a.tick_ms(60_000);
        a.settle_saves();
        a.tick_ms(60_020);
        // Past what the shelter itself had to say.
        a.settle_saves();
        a.tick_ms(76_000);
        a.settle_saves();
        a.tick_ms(76_020);
        let want = match sheltered {
            true => Toast::CardRepair,
            false => Toast::CardUnwritable,
        };
        assert_eq!(a.alarm_toast(), Some(want));
    }
}

/// Too big to fit whatever goes: nothing goes for it.
#[test]
fn another_cards_saves_are_not_given_up_for_one_that_cannot_fit() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "States");
    block(c.root(), "Saves");
    let state = Resume::Write(vec![3; 64]);
    held.write(job(c.root(), "Emerald", &[7; 32], state), &card);
    drop(held);
    let new = Console::new();
    let (held, card) = boot(&c.place(), new.root());
    block(new.root(), "States");
    block(new.root(), "Saves");
    let huge = Resume::Write(vec![3; 13 << 20]);
    held.write(job(new.root(), "Ruby", &[8; 17 << 20], huge), &card);
    assert_eq!(c.files().len(), 2);
}

/// Cut after the card was given its new identity, before anything else.
#[test]
fn a_card_known_by_its_number_is_known_again_after_a_cut() {
    let c = Console::new();
    c.number('a');
    let (held, card) = c.boot();
    refuse(c.root());
    held.write(job(c.root(), "Emerald", &[0; 1024], Resume::Keep), &card);
    drop(held);
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    // As far as the first start goes before it tries the card again.
    drop(slot::save_shelter::Shelter::open(&c.place(), c.root()));
    unblock(c.root(), "Backups");
    c.boot();
    assert_eq!(sav(c.root()), Some(vec![0; 1024]));
}

/// The card has no room for the copy: the alarm must not send anyone to look for it.
#[test]
fn a_copy_that_was_not_made_is_not_said_to_be_there() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    drop(held);
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    std::fs::write(c.root().join("Backups"), b"").unwrap();
    let (held, _) = c.boot();
    assert_eq!(held.missing().unwrap().cause, "card error");
    assert_eq!(c.files().len(), 1);
}

/// It is said once: a card that never gets better must not keep it from the screen.
#[test]
fn a_missing_save_is_said_before_the_cards_own_trouble() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let own = tempfile::tempdir().unwrap();
    std::fs::write(own.path().join("a.save"), b"slot-save 1 cut").unwrap();
    let (mut a, read_only) = common::app_playing_with_card(d.path(), "Emerald");
    let dir = own.path().to_owned();
    a.open_shelter(&Place::sound(dir));
    read_only.store(true, std::sync::atomic::Ordering::Relaxed);
    a.tick_ms(60_000);
    a.tick_ms(60_020);
    assert_eq!(a.alarm_toast(), Some(Toast::SaveMissing));
    a.tick_ms(76_000);
    a.tick_ms(76_020);
    assert_eq!(a.alarm_toast(), Some(Toast::CardRepair));
}

/// A partition with nothing left on it.
fn full(_: &Path) -> Space {
    Space {
        total: 64 << 20,
        free: 0,
        largest: None,
    }
}

/// Its identity is gone and nothing more can be written in the console: the card is still known
/// by its number.
#[test]
fn a_card_gets_its_own_with_no_room_left_in_the_console() {
    let c = Console::new();
    c.number('a');
    let (held, card) = c.boot();
    refuse(c.root());
    held.write(job(c.root(), "Emerald", &[0; 1024], Resume::Keep), &card);
    drop(held);
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    let no_room = Place {
        space: full,
        ..c.place()
    };
    let (held, card) = boot(&no_room, c.root());
    assert_eq!(held.sav(GBA, "Emerald", &card), Some(vec![0; 1024]));
    drop(held);
    unblock(c.root(), "Backups");
    let (held, _) = c.boot();
    assert!(held.missing().is_none(), "taken for another card's");
    assert_eq!(sav(c.root()), Some(vec![0; 1024]));
    assert!(c.files().is_empty());
}

/// The same, the save back on the card before the next start.
#[test]
fn a_save_that_landed_under_no_identity_is_not_said_missing() {
    let c = Console::new();
    c.number('a');
    let (held, card) = c.boot();
    refuse(c.root());
    held.write(job(c.root(), "Emerald", &[0; 1024], Resume::Keep), &card);
    drop(held);
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    unblock(c.root(), "Backups");
    let no_room = Place {
        space: full,
        ..c.place()
    };
    boot(&no_room, c.root());
    assert_eq!(sav(c.root()), Some(vec![0; 1024]));
    let copies = kept(c.root()).len();
    let (held, _) = c.boot();
    assert!(held.missing().is_none());
    assert_eq!(kept(c.root()).len(), copies);
    assert!(c.files().is_empty());
}

/// Whichever card it goes to, and whatever sent it there.
#[test]
fn a_save_that_goes_to_backups_instead_of_coming_back_is_said() {
    let said = |held: &HeldSaves| {
        let said = held.missing().expect("nothing was said");
        assert_eq!(said.file.as_deref(), Some("Emerald.sav"));
        assert_eq!(said.cause, "in Backups/saves");
    };
    // A card with an identity of its own.
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    drop(held);
    let other = Console::new();
    other.boot();
    let id = std::fs::read(other.root().join("Config/card-id.txt")).unwrap();
    assert_eq!(id.len(), 32);
    said(&boot(&c.place(), other.root()).0);
    assert!(boot(&c.place(), other.root()).0.missing().is_none());
    // Its own card, played on elsewhere.
    unblock(c.root(), "Saves");
    send(c.root(), &[9; 32]);
    said(&c.boot().0);
    assert_eq!(kept(c.root()), vec![vec![7; 32]]);
    assert!(c.boot().0.missing().is_none());
}

/// The bare mount point is a folder like another: what goes there is lost under the card.
#[test]
fn without_a_card_the_shelter_does_not_move() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    drop(held);
    let file = c.files().remove(0);
    let before = std::fs::read(&file).unwrap();
    let bare = tempfile::tempdir().unwrap();
    let out = Place {
        mounted: |_| false,
        ..c.place()
    };
    let (held, card) = boot(&out, bare.path());
    assert!(held.is_empty() && held.missing().is_some());
    block(bare.path(), "Saves");
    held.write(job(bare.path(), "Ruby", &[8; 32], Resume::Keep), &card);
    assert_eq!(held.failing().unwrap().1, "don't turn off");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(c.files().len(), 1);
    assert!(!bare.path().join("Backups").exists());
    assert!(!bare.path().join("Config/card-id.txt").exists());
    drop(held);
    unblock(c.root(), "Saves");
    c.boot();
    assert_eq!(sav(c.root()), Some(vec![7; 32]));
}

#[test]
fn a_card_is_told_from_the_folder_it_mounts_on() {
    let sys = "/dev/root / ext4 rw 0 0\ntmpfs /tmp tmpfs rw 0 0\n";
    let with = format!("{sys}/dev/mmcblk1p1 /mnt/sdcard vfat rw,noatime 0 0\n");
    let card = Path::new("/mnt/sdcard");
    assert!(mounted_in(&with, card));
    assert!(mounted_in(&with, &card.join("slot")));
    assert!(!mounted_in(sys, card));
    assert!(!mounted_in(
        &format!("{sys}tmpfs /mnt tmpfs rw 0 0\n"),
        card
    ));
    assert!(!mounted_in("", card));
}

/// What the partition gives, less than what a resume state wants whatever goes.
#[test]
fn a_full_partition_gives_nothing_up_for_what_will_not_fit() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "States");
    block(c.root(), "Saves");
    let state = Resume::Write(vec![3; 64]);
    held.write(job(c.root(), "Emerald", &[7; 32], state), &card);
    drop(held);
    let files = c.files();
    assert_eq!(files.len(), 2);
    let new = Console::new();
    let no_room = Place {
        space: full,
        ..c.place()
    };
    let (held, card) = boot(&no_room, new.root());
    block(new.root(), "States");
    block(new.root(), "Saves");
    let state = Resume::Write(vec![4; 1 << 20]);
    held.write(job(new.root(), "Ruby", &[8; 1 << 20], state), &card);
    assert_eq!(held.failing().unwrap().1, "don't turn off");
    assert_eq!(c.files(), files);
}

/// A partition 1 MiB of which is left to resume states and 4 to saves, less what its folder holds.
fn tight(dir: &Path) -> Space {
    let used: u64 =
        std::fs::read_dir(dir).map_or(0, |d| d.map(|e| e.unwrap().metadata().unwrap().len()).sum());
    Space {
        total: 64 << 20,
        free: ((5 << 20) as u64).saturating_sub(used),
        largest: None,
    }
}

#[test]
fn a_full_partition_makes_room_for_a_save_that_will_fit() {
    let c = Console::new();
    let place = Place {
        space: tight,
        ..c.place()
    };
    let (held, card) = boot(&place, c.root());
    block(c.root(), "States");
    let state = Resume::Write(vec![3; 700 << 10]);
    held.write(job(c.root(), "Emerald", &[7; 32], state), &card);
    assert_eq!(c.files().len(), 1);
    drop(held);
    let new = Console::new();
    let (held, card) = boot(&place, new.root());
    block(new.root(), "Saves");
    held.write(
        job(new.root(), "Ruby", &[8; 3500 << 10], Resume::Keep),
        &card,
    );
    assert_ne!(held.failing().unwrap().1, "don't turn off");
    assert_eq!(c.files().len(), 1);
}

fn used(dir: &Path) -> u64 {
    std::fs::read_dir(dir).map_or(0, |d| d.map(|e| e.unwrap().metadata().unwrap().len()).sum())
}

/// 1 MiB free with a resume state of 3 MiB there: both are less than a save of 5 MiB needs.
fn under_the_reserve(dir: &Path) -> Space {
    Space {
        total: 64 << 20,
        free: ((4 << 20) + (100 << 10) as u64).saturating_sub(used(dir)),
        largest: None,
    }
}

#[test]
fn a_partition_under_its_reserve_gives_nothing_up_for_nothing() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "States");
    let state = Resume::Write(vec![3; 3 << 20]);
    held.write(job(c.root(), "Emerald", &[7; 32], state), &card);
    drop(held);
    let files = c.files();
    assert_eq!(files.len(), 1);
    let new = Console::new();
    let place = Place {
        space: under_the_reserve,
        ..c.place()
    };
    let (held, card) = boot(&place, new.root());
    block(new.root(), "Saves");
    held.write(job(new.root(), "Ruby", &[8; 5 << 20], Resume::Keep), &card);
    assert_eq!(held.failing().unwrap().1, "don't turn off");
    assert_eq!(c.files(), files);
}

/// Only a word is to be kept for this card: it does not cost another card's resume state.
#[test]
fn a_state_to_copy_takes_no_room_from_another_cards() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "States");
    let state = Resume::Write(vec![3; 3 << 20]);
    held.write(job(c.root(), "Emerald", &[7; 32], state), &card);
    drop(held);
    let files = c.files();
    assert_eq!(files.len(), 1);
    let new = Console::new();
    let place = Place {
        space: under_the_reserve,
        ..c.place()
    };
    let (held, card) = boot(&place, new.root());
    let e = std::io::Error::other("no answer");
    held.read_resume(new.root(), GBA, Core::Mgba, "Ruby", Err(&e), &card);
    assert_eq!(c.files(), files);
}

/// The card lost its identity with no room in the console: what comes later still has its
/// shelter once there is some.
#[test]
fn a_state_to_copy_closes_nothing_for_want_of_room() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static ROOM: AtomicBool = AtomicBool::new(true);
    fn some_time(_: &Path) -> Space {
        Space {
            total: 64 << 20,
            free: u64::from(ROOM.load(Ordering::SeqCst)) * (32 << 20),
            largest: None,
        }
    }
    let c = Console::new();
    c.number('a');
    let place = Place {
        space: some_time,
        ..c.place()
    };
    persist::write_sav(c.root(), GBA, "Emerald", &[1; 32]).unwrap();
    let (held, card) = boot(&place, c.root());
    held.saw(GBA, "Emerald", Some(&[1; 32]));
    let e = std::io::Error::other("no answer");
    held.read_resume(c.root(), GBA, Core::Mgba, "Emerald", Err(&e), &card);
    drop(held);
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    ROOM.store(false, Ordering::SeqCst);
    let (held, card) = boot(&place, c.root());
    assert_eq!(c.words().len(), 1, "gone with nothing in its place");
    ROOM.store(true, Ordering::SeqCst);
    block(c.root(), "Saves");
    held.write(job(c.root(), "Ruby", &[8; 32], Resume::Keep), &card);
    assert_ne!(held.failing().unwrap().1, "don't turn off");
    assert_eq!(c.files().len(), 1);
    assert_eq!(c.words().len(), 1, "one more for the same state");
}

/// Makes the file one that is there and does not read, while what this gives is held.
#[cfg(windows)]
fn unreadable(path: &Path) -> std::fs::File {
    let file = std::fs::File::options().read(true).write(true).open(path);
    let file = file.unwrap();
    file.lock().unwrap();
    file
}

#[cfg(unix)]
fn unreadable(path: &Path) -> std::fs::File {
    use std::os::unix::fs::PermissionsExt;
    let file = std::fs::File::open(path).unwrap();
    file.set_permissions(std::fs::Permissions::from_mode(0o000))
        .unwrap();
    file
}

/// Which state was to be copied is not known any more: it is said, and once.
#[test]
fn a_state_to_copy_that_does_not_read_is_said_once() {
    for again in [false, true] {
        let c = Console::new();
        let (held, card) = c.boot();
        let e = std::io::Error::other("no answer");
        held.read_resume(c.root(), GBA, Core::Mgba, "Emerald", Err(&e), &card);
        drop(held);
        let word = c.words().remove(0);
        let (_, opened) = Shelter::open(&c.place(), c.root());
        assert_eq!(opened.kept.len(), 1);
        let guard = unreadable(&word);
        if std::fs::read(&word).is_ok() {
            // Nothing is unreadable to root.
            return;
        }
        let (mut shelter, unread) = Shelter::open(&c.place(), c.root());
        assert!(unread.kept.is_empty());
        assert_eq!(unread.missing.len(), 1);
        assert_eq!(unread.missing[0].cause, "copy unreadable");
        drop(guard);
        let kept = if again { opened.kept } else { Vec::new() };
        assert_eq!(shelter.keep(&kept), vec![true; kept.len()]);
        let (_, opened) = Shelter::open(&c.place(), c.root());
        assert!(opened.missing.is_empty(), "said again at each start");
        assert_eq!(opened.kept.len(), kept.len());
        let all = std::fs::read_dir(c.place().dir).unwrap().count();
        assert_eq!(all, kept.len(), "in the place of a damaged save");
    }
}

/// 1 MiB left to slot beside 13 MiB of another card's.
fn beside_another_card(dir: &Path) -> Space {
    Space {
        total: 64 << 20,
        free: ((15 << 20) + (100 << 10) as u64).saturating_sub(used(dir)),
        largest: None,
    }
}

/// Over the size of the shelter and over what the partition has: both are looked at first.
#[test]
fn the_shelters_own_size_gives_nothing_up_for_nothing() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "States");
    block(c.root(), "Saves");
    let state = Resume::Write(vec![3; 3 << 20]);
    held.write(job(c.root(), "Emerald", &[7; 10 << 20], state), &card);
    drop(held);
    assert_eq!(c.files().len(), 2);
    let new = Console::new();
    std::fs::write(new.root().join("Backups"), b"").unwrap();
    let place = Place {
        space: beside_another_card,
        ..c.place()
    };
    let (held, card) = boot(&place, new.root());
    block(new.root(), "Saves");
    held.write(job(new.root(), "Ruby", &[8; 5 << 20], Resume::Keep), &card);
    assert_eq!(held.failing().unwrap().1, "don't turn off");
    assert_eq!(c.files().len(), 2);
}

/// No identity could be given, the save landed all the same, and the game went on from it.
#[test]
fn a_save_that_landed_under_no_identity_does_not_come_back_later() {
    let c = Console::new();
    c.number('a');
    let (held, card) = c.boot();
    refuse(c.root());
    held.write(job(c.root(), "Emerald", &[0; 1024], Resume::Keep), &card);
    drop(held);
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    unblock(c.root(), "Backups");
    let no_room = Place {
        space: full,
        ..c.place()
    };
    let (held, card) = boot(&no_room, c.root());
    assert_eq!(sav(c.root()), Some(vec![0; 1024]));
    held.write(job(c.root(), "Emerald", &[6; 1024], Resume::Keep), &card);
    drop(held);
    let (held, _) = c.boot();
    assert!(held.missing().is_none(), "a newer one is there");
    assert_eq!(sav(c.root()), Some(vec![6; 1024]));
}

#[test]
fn every_save_that_goes_to_backups_is_said() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 32], Resume::Keep), &card);
    held.write(job(c.root(), "Ruby", &[8; 32], Resume::Keep), &card);
    drop(held);
    let other = Console::new();
    let (held, _) = boot(&c.place(), other.root());
    let mut said = Vec::new();
    while let Some(missing) = held.missing() {
        assert_eq!(missing.cause, "in Backups/saves");
        said.extend(missing.file);
        held.let_go_missing();
    }
    said.sort();
    assert_eq!(said, ["Emerald.sav", "Ruby.sav"]);
}

/// The way Linux lists them, card in then card out.
#[test]
fn the_card_is_looked_for_where_the_system_lists_its_mounts() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("mounts");
    let sys = "/dev/root / squashfs ro,relatime 0 0\n\
        devtmpfs /dev devtmpfs rw,relatime,size=490468k,nr_inodes=122617,mode=755 0 0\n\
        proc /proc proc rw,relatime 0 0\n\
        tmpfs /tmp tmpfs rw,relatime 0 0\n\
        /dev/mmcblk0p6 /data ext4 rw,relatime,data=ordered 0 0\n";
    let card = "/dev/mmcblk0p7 /mnt/sdcard vfat rw,noatime,fmask=0022,errors=remount-ro 0 0\n";
    let spaced = "/dev/mmcblk1p1 /mnt/My\\040card exfat rw,noatime 0 0\n";
    let on = |text: &str, root: &str| {
        std::fs::write(&file, text).unwrap();
        mounted_from(&file, Path::new(root))
    };
    assert!(on(&format!("{sys}{card}"), "/mnt/sdcard"));
    assert!(!on(sys, "/mnt/sdcard"));
    assert!(on(&format!("{sys}{spaced}"), "/mnt/My card"));
    assert!(!on(&format!("{sys}{spaced}"), "/mnt/My"));
    assert!(!mounted_from(
        &d.path().join("none"),
        Path::new("/mnt/sdcard")
    ));
}

/// Room for a small file and not for a big one.
fn room_for_a_small_one(_: &Path) -> Space {
    Space {
        total: 64 << 20,
        free: (1 << 20) + 4096,
        largest: None,
    }
}

/// Two of them, with room in the console for a small one: newer saves reach the card, and those
/// are over.
#[test]
fn files_of_a_card_that_lost_its_identity_do_not_come_back_later() {
    let c = Console::new();
    c.number('a');
    let (held, card) = c.boot();
    refuse(c.root());
    let big: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(c.root().join("Saves/GBA/Ruby.sav"), &big).unwrap();
    held.write(job(c.root(), "Emerald", &[0; 1024], Resume::Keep), &card);
    held.write(job(c.root(), "Ruby", &[0; 100_000], Resume::Keep), &card);
    assert_eq!(c.files().len(), 2);
    drop(held);
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    unblock(c.root(), "Backups");
    let place = Place {
        space: room_for_a_small_one,
        ..c.place()
    };
    let (held, card) = boot(&place, c.root());
    assert_eq!(sav(c.root()), Some(vec![0; 1024]));
    held.write(job(c.root(), "Emerald", &[6; 1024], Resume::Keep), &card);
    held.write(job(c.root(), "Ruby", &[6; 100_000], Resume::Keep), &card);
    drop(held);
    let (held, _) = c.boot();
    assert_eq!(held.missing(), None, "a newer one is there");
    assert_eq!(sav(c.root()), Some(vec![6; 1024]));
    assert!(c.files().is_empty());
}

/// 2 MiB left to slot beside 13 MiB of another card's.
fn a_little_more_beside(dir: &Path) -> Space {
    Space {
        total: 64 << 20,
        free: ((16 << 20) + (100 << 10) as u64).saturating_sub(used(dir)),
        largest: None,
    }
}

/// It has a file there already: a bigger one needs its room all the same.
#[test]
fn a_save_that_grows_gives_nothing_up_for_nothing() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "States");
    block(c.root(), "Saves");
    let state = Resume::Write(vec![3; 3 << 20]);
    held.write(job(c.root(), "Emerald", &[7; 10 << 20], state), &card);
    drop(held);
    let new = Console::new();
    std::fs::write(new.root().join("Backups"), b"").unwrap();
    let place = Place {
        space: a_little_more_beside,
        ..c.place()
    };
    let (held, card) = boot(&place, new.root());
    block(new.root(), "Saves");
    let grown = |len| job(new.root(), "Ruby", &vec![8; len], Resume::Keep);
    held.write(grown(1 << 20), &card);
    assert_ne!(held.failing().unwrap().1, "don't turn off");
    assert_eq!(c.files().len(), 3);
    held.write(grown(5 << 20), &card);
    assert_eq!(held.failing().unwrap().1, "don't turn off");
    assert_eq!(c.files().len(), 3);
}

/// The card gets no identity to note the copy under: it is still said once.
#[test]
fn another_cards_save_is_said_once_while_the_card_can_have_no_name() {
    let dead = Console::new();
    let (held, card) = dead.boot();
    block(dead.root(), "Saves");
    held.write(job(dead.root(), "Ruby", &[8; 32], Resume::Keep), &card);
    drop(held);
    // This one never takes its resume state, and gives the save it goes with.
    let c = Console::new();
    let (held, card) = boot(&dead.place(), c.root());
    block(c.root(), "States");
    let state = Resume::Write(vec![3; 64]);
    held.write(job(c.root(), "Emerald", &[5; 32], state), &card);
    drop(held);
    assert_eq!(dead.files().len(), 2);
    std::fs::remove_dir_all(c.root().join("Backups")).unwrap();
    let id = c.root().join("Config/card-id.txt");
    std::fs::remove_file(&id).unwrap();
    // Whatever is there does not read, and stays.
    std::fs::create_dir(&id).unwrap();
    let no_room = Place {
        space: full,
        ..dead.place()
    };
    let mut said = Vec::new();
    let mut written = Vec::new();
    for _ in 0..3 {
        let (held, _) = boot(&no_room, c.root());
        while let Some(missing) = held.missing() {
            said.extend(missing.file);
            held.let_go_missing();
        }
        let mut all: Vec<_> = dead
            .files()
            .iter()
            .map(|f| std::fs::read(f).unwrap())
            .collect();
        all.sort();
        written.push(all);
    }
    assert!(written[1] == written[2], "written again at each start");
    said.sort();
    // Its own too: nothing tells that card any more.
    assert_eq!(said, ["Emerald.sav", "Ruby.sav"]);
}

/// Two cards that began with the same save each refused another: only its own goes back on the
/// one that lost its identity.
#[test]
fn a_card_that_lost_its_identity_is_not_given_anothers_save() {
    let c = Console::new();
    c.number('a');
    let (held, card) = c.boot();
    refuse(c.root());
    let big: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(c.root().join("Saves/GBA/Ruby.sav"), &big).unwrap();
    held.write(job(c.root(), "Emerald", &[0; 1024], Resume::Keep), &card);
    held.write(job(c.root(), "Ruby", &[0; 100_000], Resume::Keep), &card);
    drop(held);
    let twin = Console::new();
    twin.number('b');
    twin.boot();
    refuse(twin.root());
    let (held, card) = boot(&c.place(), twin.root());
    held.write(
        job(twin.root(), "Emerald", &[0xff; 1024], Resume::Keep),
        &card,
    );
    drop(held);
    assert_eq!(c.files().len(), 3);
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    unblock(c.root(), "Backups");
    let place = Place {
        space: room_for_a_small_one,
        ..c.place()
    };
    boot(&place, c.root());
    assert_eq!(sav(c.root()), Some(vec![0; 1024]));
    let other = [0xff; 1024];
    let sheltered = |f: &PathBuf| std::fs::read(f).unwrap().ends_with(&other);
    assert!(c.files().iter().any(sheltered), "the other one is nowhere");
}

/// Two cards from the same save, each with its own that it refused, then one loses its identity.
#[test]
fn two_cards_from_the_same_save_each_get_their_own_when_one_loses_its_identity() {
    let (a, b) = (Console::new(), Console::new());
    a.number('a');
    b.number('b');
    // Both known to the console before.
    boot(&a.place(), a.root());
    boot(&a.place(), b.root());
    let good = refuse(a.root());
    refuse(b.root());
    let (of_a, of_b) = (&good[..512], &good[..600]);
    for (c, sav) in [(&a, of_a), (&b, of_b)] {
        let (held, card) = boot(&a.place(), c.root());
        let state = Resume::Write(sav.to_vec());
        block(c.root(), "States");
        held.write(job(c.root(), "Emerald", sav, state), &card);
    }
    assert_eq!(a.files().len(), 4);
    std::fs::remove_file(a.root().join("Config/card-id.txt")).unwrap();
    // The card still takes no copy: everything waits.
    boot(&a.place(), a.root());
    assert_eq!(a.files().len(), 4);
    unblock(a.root(), "Backups");
    unblock(a.root(), "States");
    boot(&a.place(), a.root());
    assert_eq!(sav(a.root()), Some(of_a.to_vec()));
    assert_eq!(resume(a.root()), Some(of_a.to_vec()));
    // The other card still gets its own.
    unblock(b.root(), "Backups");
    unblock(b.root(), "States");
    boot(&a.place(), b.root());
    assert_eq!(sav(b.root()), Some(of_b.to_vec()));
    assert_eq!(resume(b.root()), Some(of_b.to_vec()));
}

static OUT: AtomicBool = AtomicBool::new(false);

fn in_place(_: &Path) -> bool {
    !OUT.load(Ordering::Relaxed)
}

/// The player expects a card that is out to be said out, not said to have an error.
#[test]
fn a_card_that_is_out_is_not_said_to_have_an_error() {
    let cause = |out: bool| {
        let (d, own) = (
            tmp_root_with_carts(&["Emerald"]),
            tempfile::tempdir().unwrap(),
        );
        OUT.store(false, Ordering::Relaxed);
        let place = Place {
            mounted: in_place,
            ..Place::sound(own.path().join("slot-saves"))
        };
        let (held, card) = (HeldSaves::default(), CardWrites::default());
        held.open_shelter(&place, d.path(), &card);
        match out {
            true => OUT.store(true, Ordering::Relaxed),
            false => block(d.path(), "Saves"),
        }
        held.write(job(d.path(), "Emerald", &[7; 32], Resume::Keep), &card);
        let said = held.failing().expect("setup: the card took it").1;
        OUT.store(false, Ordering::Relaxed);
        said
    };
    assert_ne!(
        cause(true),
        cause(false),
        "a card out and a bad card are said the same"
    );
}

/// The player expects a save to wait for its own card, not to go on the one put in instead.
#[test]
fn a_held_save_does_not_go_on_another_card() {
    let (d, own) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (root, away) = (d.path().join("card"), d.path().join("away"));
    slot::root::ensure(&root);
    let place = Place::sound(own.path().join("slot-saves"));
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    held.open_shelter(&place, &root, &card);
    block(&root, "Saves");
    held.write(job(&root, "Emerald", &[7; 32], Resume::Keep), &card);
    assert!(
        !held.is_empty() && !held.exposed(),
        "setup: not held, or not sheltered"
    );
    // Another card in its place, slot still running.
    std::fs::rename(&root, &away).unwrap();
    slot::root::ensure(&root);
    held.retry(&card);
    let on_other = sav(&root);
    drop(held);
    // The first one again, at the next start.
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::rename(&away, &root).unwrap();
    unblock(&root, "Saves");
    let (held, card) = (HeldSaves::default(), CardWrites::default());
    held.open_shelter(&place, &root, &card);
    let (own, other) = (sav(&root).is_some(), on_other.is_some());
    assert_eq!(
        (own, other),
        (true, false),
        "(on its own card, on the other one)"
    );
}
