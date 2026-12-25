//! The console keeps a save for a card that refuses it. When the newest does not fit there, the
//! older one, or nothing, never passes for it: the next start with that card says so.

mod common;

use std::cell::Cell;
use std::path::{Path, PathBuf};

use common::tmp_root_with_carts;
use slot::app::App;
use slot::card_log::CardWrites;
use slot::held_saves::{HeldSaves, Job, Resume};
use slot::persist;
use slot::save_shelter::{Kept, Kind, Missing, Place, Shelter};
use slot::server::Space;
use slot_store::{Core, Platform};
use slot_ui::Toast;

const GBA: Platform = Platform::Gba;
const MIB: u64 = 1 << 20;
const SAVE_LOST: &str = "card error";
const MOMENT_LOST: &str = "last moment lost";

thread_local! {
    /// What the console's own memory has left.
    static FREE: Cell<u64> = const { Cell::new(32 * MIB) };
}

fn free(_: &Path) -> Space {
    Space { total: 64 * MIB, free: FREE.get(), largest: None }
}

type Run = (HeldSaves, CardWrites);

struct Console {
    card: tempfile::TempDir,
    own: tempfile::TempDir,
}

impl Console {
    fn new() -> Self {
        FREE.set(32 * MIB);
        Console { card: card(), own: tempfile::tempdir().unwrap() }
    }

    fn root(&self) -> &Path {
        self.card.path()
    }

    fn place(&self) -> Place {
        Place { space: free, ..Place::sound(self.own.path().join("slot-saves")) }
    }

    fn boot(&self) -> Run {
        self.boot_with(self.root())
    }

    fn boot_with(&self, root: &Path) -> Run {
        let (held, card) = Run::default();
        held.open_shelter(&self.place(), root, &card);
        (held, card)
    }

    fn files(&self, ext: &str) -> Vec<PathBuf> {
        std::fs::read_dir(self.place().dir).map_or(Vec::new(), |d| {
            d.map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == ext)).collect()
        })
    }

    fn words(&self) -> Vec<PathBuf> {
        self.files("lost")
    }

    /// The first save is kept in the console, the next, `last`, finds no room there.
    fn lose(&self, last: &[u8]) -> Run {
        let (held, card) = self.boot();
        block(self.root(), "Saves");
        held.write(job(self.root(), "Emerald", &[1; 32]), &card);
        assert!(!held.exposed(), "setup: the first is not kept");
        FREE.set(0);
        held.write(job(self.root(), "Emerald", last), &card);
        assert!(held.exposed(), "setup: the last is kept");
        (held, card)
    }
}

fn card() -> tempfile::TempDir {
    let card = tempfile::tempdir().unwrap();
    slot::root::ensure(card.path());
    card
}

fn block(root: &Path, dir: &str) {
    let dir = root.join(dir);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::write(&dir, b"").unwrap();
}

fn unblock(root: &Path, dir: &str) {
    std::fs::remove_file(root.join(dir)).unwrap();
}

fn job(root: &Path, stem: &str, sav: &[u8]) -> Job {
    Job {
        root: root.to_owned(),
        platform: GBA,
        core: Core::Mgba,
        stem: stem.into(),
        sav: Some(sav.to_vec()),
        resume: Resume::Keep,
        verb: "test",
    }
}

fn with_state(root: &Path, stem: &str, sav: &[u8], state: Vec<u8>) -> Job {
    Job { resume: Resume::Write(state), ..job(root, stem, sav) }
}

fn sav(root: &Path) -> Option<Vec<u8>> {
    persist::read_sav(root, GBA, "Emerald").unwrap()
}

fn state(root: &Path) -> Option<Vec<u8>> {
    persist::read_resume(root, GBA, Core::Mgba, "Emerald").unwrap()
}

/// Everything said, in turn.
fn told(held: &HeldSaves) -> Vec<(String, &'static str)> {
    let mut all = Vec::new();
    while let Some(Missing { file, cause }) = held.missing() {
        all.push((file.unwrap_or_default(), cause));
        held.let_go_missing();
    }
    all
}

fn emerald(cause: &'static str) -> Vec<(String, &'static str)> {
    vec![("Emerald.sav".into(), cause)]
}

/// The player expects the last save back, or to be told that the one that is back is older.
#[test]
fn an_older_sheltered_save_does_not_pass_for_the_last_one() {
    let c = Console::new();
    drop(c.lose(&[2; 64 << 10]));
    unblock(c.root(), "Saves");
    let (held, _) = c.boot();
    assert_eq!(sav(c.root()), Some(vec![1; 32]), "setup: the older one is back");
    assert_eq!(told(&held), emerald(SAVE_LOST));
}

#[test]
fn a_save_that_never_had_its_room_is_said() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    FREE.set(0);
    held.write(job(c.root(), "Emerald", &[2; 32]), &card);
    drop(held);
    unblock(c.root(), "Saves");
    let (held, _) = c.boot();
    assert_eq!(sav(c.root()), None);
    assert_eq!(told(&held), emerald(SAVE_LOST));
}

/// Until it was on the screen long enough, a power off does not take it away. Then it does not
/// come back.
#[test]
fn it_is_said_until_heard_and_then_no_more() {
    let c = Console::new();
    drop(c.lose(&[2; 32]));
    unblock(c.root(), "Saves");
    assert!(c.boot().0.missing().is_some());
    let (held, _) = c.boot();
    assert_eq!(told(&held), emerald(SAVE_LOST), "not heard, and not said again");
    assert!(c.words().is_empty());
    assert_eq!(told(&c.boot().0), []);
}

/// The card still refuses: the older one stays kept, and that is no newer version.
#[test]
fn it_is_said_while_the_card_still_refuses() {
    let c = Console::new();
    drop(c.lose(&[2; 32]));
    FREE.set(32 * MIB);
    drop(c.boot());
    let (held, card) = c.boot();
    assert!(held.missing().is_some(), "gone though nothing newer is safe");
    // Heard by nobody yet, and a newer one is safe.
    held.write(job(c.root(), "Emerald", &[3; 32]), &card);
    assert!(!held.exposed() && c.words().is_empty());
}

/// A word written again since is another loss: the end of the first one's turn leaves it there.
#[test]
fn hearing_of_one_loss_does_not_hide_the_next() {
    let c = Console::new();
    drop(c.lose(&[2; 32]));
    let (held, card) = c.boot();
    held.write(job(c.root(), "Emerald", &[3; 32]), &card);
    assert!(held.exposed(), "setup");
    told(&held);
    drop(held);
    unblock(c.root(), "Saves");
    assert_eq!(told(&c.boot().0), emerald(SAVE_LOST));
}

#[test]
fn nothing_is_said_once_the_save_is_on_its_card() {
    let c = Console::new();
    let (held, card) = c.lose(&[2; 32]);
    assert_eq!(c.words().len(), 1);
    unblock(c.root(), "Saves");
    assert!(held.retry(&card));
    assert_eq!(sav(c.root()), Some(vec![2; 32]));
    assert!(c.words().is_empty() && c.files("save").is_empty());
    assert_eq!(told(&c.boot().0), []);
}

#[test]
fn nothing_is_said_once_the_console_has_room_again() {
    let c = Console::new();
    let (held, card) = c.lose(&[2; 32]);
    assert_eq!(c.words().len(), 1);
    FREE.set(32 * MIB);
    held.retry(&card);
    assert!(!held.exposed() && c.words().is_empty());
    drop(held);
    unblock(c.root(), "Saves");
    assert_eq!(told(&c.boot().0), []);
    assert_eq!(sav(c.root()), Some(vec![2; 32]));
}

/// The power goes with the save safe, in the console or on the card, and its word still there.
#[test]
fn a_cut_before_the_word_goes_says_nothing_false() {
    for (on_card, last) in [(false, [2u8; 32]), (false, [3; 32]), (true, [2; 32])] {
        let c = Console::new();
        let (held, card) = c.lose(&[2; 32]);
        let word = c.words().remove(0);
        let before = std::fs::read(&word).unwrap();
        match on_card {
            true => unblock(c.root(), "Saves"),
            false => FREE.set(32 * MIB),
        }
        held.write(job(c.root(), "Emerald", &last), &card);
        assert!(!word.exists(), "setup");
        drop(held);
        std::fs::write(&word, before).unwrap();
        if !on_card {
            unblock(c.root(), "Saves");
        }
        let (held, _) = c.boot();
        assert_eq!(told(&held), [], "on the card: {on_card}, {}", last[0]);
        assert_eq!(sav(c.root()), Some(last.to_vec()));
        assert!(c.words().is_empty());
    }
}

/// The card has the last save, and the power goes with the older one and the word still there.
#[test]
fn a_cut_right_after_the_card_took_it_does_not_say_it_is_lost() {
    let c = Console::new();
    let (held, card) = c.lose(&[2; 32]);
    let there = [c.words().remove(0), c.files("save").remove(0)];
    let before = there.each_ref().map(|p| std::fs::read(p).unwrap());
    unblock(c.root(), "Saves");
    assert!(held.retry(&card));
    drop(held);
    for (path, bytes) in there.iter().zip(before) {
        assert!(!path.exists(), "setup");
        std::fs::write(path, bytes).unwrap();
    }
    let (held, _) = c.boot();
    let said = told(&held);
    assert!(!said.contains(&emerald(SAVE_LOST)[0]), "{said:?}");
    assert_eq!(sav(c.root()), Some(vec![2; 32]));
    assert!(c.words().is_empty());
}

/// Nothing older was kept: the word is all there is, and goes as the card takes the save.
#[test]
fn a_word_alone_goes_once_the_save_is_on_its_card() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    FREE.set(0);
    held.write(job(c.root(), "Emerald", &[2; 32]), &card);
    assert!(c.words().len() == 1 && c.files("save").is_empty(), "setup");
    unblock(c.root(), "Saves");
    assert!(held.retry(&card));
    assert!(c.words().is_empty());
}

/// Nothing is held any more, but the card in is another: that does not say its own has the save.
#[test]
fn a_word_stays_while_another_card_is_in() {
    let c = Console::new();
    drop(c.boot());
    let (mut shelter, _) = Shelter::open(&c.place(), c.root());
    let kept = Kept {
        kind: Kind::Sav,
        platform: GBA,
        stem: "Emerald".into(),
        was: Some(None),
        ahead: Vec::new(),
        over: None,
        lost_id: false,
        bytes: std::sync::Arc::new(vec![2; 32]),
    };
    FREE.set(0);
    assert_eq!(shelter.keep(&[kept]), [false]);
    let id = c.root().join("Config/card-id.txt");
    let own = std::fs::read(&id).unwrap();
    std::fs::write(&id, [b'b'; 32]).unwrap();
    shelter.keep(&[]);
    assert_eq!(c.words().len(), 1);
    std::fs::write(&id, own).unwrap();
    shelter.keep(&[]);
    assert!(c.words().is_empty());
}

/// Another card, with the same game, hears nothing of it and takes nothing away.
#[test]
fn it_waits_for_its_own_card() {
    let c = Console::new();
    drop(c.lose(&[2; 32]));
    let word = std::fs::read(&c.words()[0]).unwrap();
    let other = card();
    persist::write_sav(other.path(), GBA, "Emerald", &[9; 32]).unwrap();
    let (held, writes) = c.boot_with(other.path());
    let said = told(&held);
    assert!(said.iter().all(|(_, cause)| *cause == "in Backups/saves"), "{said:?}");
    held.write(job(other.path(), "Emerald", &[8; 32]), &writes);
    held.retry(&writes);
    drop(held);
    assert_eq!(std::fs::read(&c.words()[0]).unwrap(), word);
    unblock(c.root(), "Saves");
    assert_eq!(told(&c.boot().0), emerald(SAVE_LOST));
}

/// Its identity gone, the card is known by its save: so is its word.
#[test]
fn a_card_that_lost_its_identity_is_told_all_the_same() {
    let c = Console::new();
    persist::write_sav(c.root(), GBA, "Emerald", &[5; 1024]).unwrap();
    let (held, card) = c.boot();
    // Read, and not written: the copy a blank one wants has no room.
    std::fs::write(c.root().join("Backups"), b"").unwrap();
    FREE.set(0);
    held.write(job(c.root(), "Emerald", &[0; 1024]), &card);
    assert!(held.exposed(), "setup");
    drop(held);
    std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
    assert!(c.boot().0.missing().is_some());
    // Known by its new identity from now on.
    let (held, _) = c.boot();
    assert_eq!(told(&held), emerald(SAVE_LOST));
    assert!(c.words().is_empty());
}

/// Its identity gone while the game is on, in any way: the older one is back on the card, and it
/// is said, until heard, whatever the shelter still holds by then.
#[test]
fn a_card_that_loses_its_identity_in_a_game_is_told_all_the_same() {
    let ways: [fn(&Path); 3] = [
        |_| {},
        |id| std::fs::write(id, b"b").unwrap(),
        |id| std::fs::create_dir(id).unwrap(),
    ];
    for (i, way) in ways.iter().enumerate() {
        for had in [true, false] {
            let what = format!("way {i}, had a save: {had}");
            let c = Console::new();
            if had {
                persist::write_sav(c.root(), GBA, "Emerald", &[9; 32]).unwrap();
            }
            let (held, card) = c.boot();
            held.saw(GBA, "Emerald", had.then_some(&[9; 32][..]));
            let id = c.root().join("Config/card-id.txt");
            std::fs::remove_file(&id).unwrap();
            way(&id);
            held.write(job(c.root(), "Emerald", &[1; 32]), &card);
            assert!(!held.exposed(), "{what}: setup");
            FREE.set(0);
            held.write(job(c.root(), "Emerald", &[2; 32]), &card);
            assert!(held.exposed(), "{what}: setup");
            drop(held);
            FREE.set(32 * MIB);
            for start in 1..=2 {
                let (held, _) = c.boot();
                assert_eq!(sav(c.root()), Some(vec![1; 32]), "{what}, start {start}");
                assert!(held.missing().is_some(), "{what}, start {start}: nothing is said");
            }
            assert_eq!(told(&c.boot().0), emerald(SAVE_LOST), "{what}");
            assert!(c.words().is_empty(), "{what}");
            assert_eq!(told(&c.boot().0), [], "{what}");
        }
    }
}

/// Two cards had the same save, each lost its last one, and one of them its identity too: which
/// it is cannot be told, so it is said, and both words stay for the other.
#[test]
fn a_loss_two_cards_may_have_is_said_and_stays_for_the_other() {
    for older in [false, true] {
        let c = Console::new();
        let other = card();
        // Each has its identity before anything is lost.
        for root in [c.root(), other.path()] {
            drop(c.boot_with(root));
        }
        for (root, byte) in [(c.root(), 1), (other.path(), 3)] {
            persist::write_sav(root, GBA, "Emerald", &[9; 1024]).unwrap();
            FREE.set(32 * MIB);
            let (held, card) = c.boot_with(root);
            held.saw(GBA, "Emerald", Some(&[9; 1024]));
            // Read, and not written: the copy a blank one wants has no room.
            block(root, "Backups");
            if older {
                held.write(job(root, "Emerald", &[0; 512 + 1]), &card);
                held.write(job(root, "Emerald", &[0; 512]), &card);
            }
            FREE.set(0);
            held.write(job(root, "Emerald", &vec![0; 512 - byte]), &card);
            assert!(held.exposed(), "setup, {older}");
        }
        FREE.set(32 * MIB);
        assert_eq!(c.words().len(), 2, "setup, {older}");
        std::fs::remove_file(c.root().join("Config/card-id.txt")).unwrap();
        let said = told(&c.boot().0);
        assert!(said.contains(&emerald(SAVE_LOST)[0]), "{older}: {said:?}");
        assert_eq!(c.words().len(), 2, "{older}");
        assert!(told(&c.boot_with(other.path()).0).contains(&emerald(SAVE_LOST)[0]), "{older}");
    }
}

/// The older one was given back, not heard of, and the game went on from it: nothing to say.
#[test]
fn a_game_that_went_on_since_is_not_said_to_be_lost() {
    let c = Console::new();
    drop(c.lose(&[2; 32]));
    unblock(c.root(), "Saves");
    let (held, card) = c.boot();
    assert!(held.missing().is_some(), "setup");
    held.write(job(c.root(), "Emerald", &[4; 32]), &card);
    drop(held);
    assert_eq!(told(&c.boot().0), []);
    assert_eq!(sav(c.root()), Some(vec![4; 32]));
    assert!(c.words().is_empty());
}

/// The player expects the place kept for a first card back with it, or to be told it is gone.
#[test]
fn a_resume_state_that_waits_for_its_card_is_not_dropped_in_silence() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    block(c.root(), "States");
    held.write(with_state(c.root(), "Emerald", &[7; 10 << 20], vec![3; 3 << 20]), &card);
    assert!(!held.exposed(), "setup");
    drop(held);
    let other = self::card();
    let (held, card) = c.boot_with(other.path());
    block(other.path(), "Saves");
    held.write(job(other.path(), "Ruby", &[8; 5 << 20]), &card);
    assert!(!held.exposed(), "setup");
    drop(held);
    unblock(c.root(), "Saves");
    unblock(c.root(), "States");
    let (held, _) = c.boot();
    assert!(sav(c.root()).is_some() && state(c.root()).is_none(), "setup");
    let said = told(&held);
    assert!(said.contains(&emerald(MOMENT_LOST)[0]), "{said:?}");
}

/// This card's own, the save safe and the place not.
#[test]
fn a_resume_state_with_no_room_is_said_and_the_save_is_back() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    block(c.root(), "States");
    FREE.set(2 * MIB);
    held.write(with_state(c.root(), "Emerald", &[7; 32], vec![3; 64]), &card);
    assert!(held.exposed(), "setup");
    drop(held);
    unblock(c.root(), "Saves");
    unblock(c.root(), "States");
    let (held, _) = c.boot();
    assert_eq!(sav(c.root()), Some(vec![7; 32]));
    assert_eq!(told(&held), emerald(MOMENT_LOST));
}

/// One game, one thing to say: the save, which counts for more.
#[test]
fn a_save_and_its_resume_state_lost_are_said_once() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    block(c.root(), "States");
    FREE.set(0);
    held.write(with_state(c.root(), "Emerald", &[7; 32], vec![3; 64]), &card);
    drop(held);
    unblock(c.root(), "Saves");
    unblock(c.root(), "States");
    assert_eq!(told(&c.boot().0), emerald(SAVE_LOST));
    assert!(c.words().is_empty());
    assert_eq!(told(&c.boot().0), []);
}

/// A save copied to another card gave its room up: its own card is told.
#[test]
fn a_save_that_gave_its_room_up_is_said_to_its_card() {
    let c = Console::new();
    let (held, card) = c.boot();
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[7; 12 << 20]), &card);
    drop(held);
    let other = self::card();
    let (held, card) = c.boot_with(other.path());
    block(other.path(), "Saves");
    held.write(job(other.path(), "Ruby", &[8; 6 << 20]), &card);
    assert!(!held.exposed(), "setup");
    drop(held);
    unblock(c.root(), "Saves");
    let (held, _) = c.boot();
    assert_eq!(sav(c.root()), None, "setup");
    let said = told(&held);
    assert!(said.contains(&emerald(SAVE_LOST)[0]), "{said:?}");
}

/// What a slot from before the word reads: it looks at no such file.
#[test]
fn an_older_slot_passes_over_the_word() {
    let c = Console::new();
    drop(c.lose(&[2; 32]));
    let known = ["save", "unseen", "tmp", "damaged"];
    let word = c.words().remove(0);
    assert!(known.iter().all(|e| word.extension().unwrap() != *e));
    assert!(!word.file_name().unwrap().to_string_lossy().starts_with('.'));
    // That slot gave the older one back, and the game went on: the word says nothing false of
    // what the console has kept since.
    std::fs::remove_file(c.files("save").remove(0)).unwrap();
    unblock(c.root(), "Saves");
    persist::write_sav(c.root(), GBA, "Emerald", &[2; 32]).unwrap();
    assert_eq!(told(&c.boot().0), []);
}

/// A folder in memory keeps nothing, a word no more than a save.
#[test]
fn a_shelter_in_memory_gets_no_word() {
    let c = Console::new();
    let place = Place { lasting: false, ..c.place() };
    let (held, card) = Run::default();
    held.open_shelter(&place, c.root(), &card);
    block(c.root(), "Saves");
    held.write(job(c.root(), "Emerald", &[2; 32]), &card);
    assert_eq!(held.failing().unwrap().1, "don't turn off");
    assert!(!place.dir.exists());
}

/// Something is lost, and which can no longer be read.
#[test]
fn a_damaged_word_is_said_once_without_a_name() {
    let c = Console::new();
    drop(c.lose(&[2; 32]));
    std::fs::write(c.words().remove(0), b"slot-lost").unwrap();
    unblock(c.root(), "Saves");
    assert_eq!(told(&c.boot().0), [(String::new(), "copy unreadable")]);
    assert_eq!(told(&c.boot().0), []);
}

/// Written when the loss changes, not at every try.
#[test]
fn the_word_is_not_written_again_for_the_same_loss() {
    let c = Console::new();
    let (held, card) = c.lose(&[2; 32]);
    let word = c.words().remove(0);
    let before = std::fs::read(&word).unwrap();
    std::fs::write(&word, b"seen").unwrap();
    held.retry(&card);
    assert_eq!(std::fs::read(&word).unwrap(), b"seen");
    held.write(job(c.root(), "Emerald", &[3; 32]), &card);
    let after = std::fs::read(&word).unwrap();
    assert!(after != b"seen" && after != before);
}

/// A save may use what is left to the system, down to 1 MiB. A resume state may not.
#[test]
fn a_save_goes_into_the_reserve_and_a_resume_state_does_not() {
    let safe = |free: u64, state: bool| {
        let c = Console::new();
        let (held, card) = c.boot();
        FREE.set(free);
        block(c.root(), "States");
        if state {
            held.write(with_state(c.root(), "Emerald", &[7; 32], vec![3; 64 << 10]), &card);
        } else {
            block(c.root(), "Saves");
            held.write(job(c.root(), "Emerald", &[7; 64 << 10]), &card);
        }
        !held.exposed()
    };
    let room = 128 << 10;
    assert!(safe(MIB + room, false), "a save, 1 MiB left");
    assert!(!safe(MIB + 1024, false), "a save, under 1 MiB");
    assert!(!safe(4 * MIB - room, true), "a resume state, under 4 MiB");
    assert!(safe(4 * MIB + room, true), "a resume state, 4 MiB left");
}

/// The alarm the player sees at the next start, for as long as a missing save is said.
#[test]
fn the_alarm_says_it_at_the_next_start() {
    let own = tempfile::tempdir().unwrap();
    let d = tmp_root_with_carts(&["Emerald"]);
    FREE.set(0);
    let place = Place { space: free, ..Place::sound(own.path().join("slot-saves")) };
    let (held, card) = Run::default();
    held.open_shelter(&place, d.path(), &card);
    block(d.path(), "Saves");
    held.write(job(d.path(), "Emerald", &[2; 32]), &card);
    drop(held);
    unblock(d.path(), "Saves");
    let mut a = App::boot(d.path());
    a.open_shelter(&place);
    a.tick_ms(1_000);
    a.tick_ms(1_020);
    assert_eq!(a.alarm_toast(), Some(Toast::SaveMissing));
    assert_eq!(a.failing_save(), Some(("Emerald.sav".into(), SAVE_LOST)));
}
