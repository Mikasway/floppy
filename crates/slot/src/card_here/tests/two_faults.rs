//! The card's identity goes while a game is on, and something else goes wrong with it.

use super::*;
use crate::server::space::Space;

const MGBA: Core = Core::Mgba;

fn no_room(_: &Path) -> Space {
    Space { total: 64 << 20, free: 1 << 20, largest: None }
}

/// What the shelter has against it.
#[derive(Clone, Copy, Debug)]
enum Shut {
    InMemory,
    Full,
}

impl Shut {
    const ALL: [Shut; 2] = [Shut::InMemory, Shut::Full];

    fn place(self, c: &Console) -> Place {
        match self {
            Shut::InMemory => c.place(false),
            Shut::Full => Place { space: no_room, ..c.place(true) },
        }
    }
}

impl Console {
    fn restart_at(&mut self, place: &Place) {
        (self.held, self.card) = Default::default();
        self.held.open_shelter(place, &self.root(), &self.card);
    }

    /// The game is put in, and starts from what the card has.
    fn put_in(&self) {
        let root = self.root();
        assert_eq!(self.held.sav(GBA, "Emerald", &self.card), None);
        let sav = persist::read_sav(&root, GBA, "Emerald").unwrap();
        self.held.saw(GBA, "Emerald", sav.as_deref());
        assert_eq!(self.held.resume(GBA, MGBA, "Emerald", &self.card), None);
        let state = persist::read_resume(&root, GBA, MGBA, "Emerald").unwrap();
        let there = state.as_deref().map(crate::save_shelter::print);
        self.held.saw_resume(GBA, MGBA, "Emerald", there);
        if there.is_some() {
            self.held.read_resume(&root, GBA, MGBA, "Emerald", Ok(()), &self.card);
        }
    }

    fn state(&self, byte: u8) -> bool {
        self.held.write(self.job(None, Resume::Write(vec![byte; 64])), &self.card).ok
    }

    /// Without an identity, a save and its resume state, then another save alone; its identity
    /// back before the next start, or not.
    fn save_alone(&mut self, place: &Place, back: bool) {
        self.restart_at(place);
        self.put_in();
        let (id, away) = (self.root().join(CARD_ID), self.d.path().join("id"));
        std::fs::rename(&id, &away).unwrap();
        self.play(3, 4);
        self.held.write(self.job(Some(vec![5; 32]), Resume::Keep), &self.card);
        assert!(!self.held.exposed(), "nowhere but in memory");
        if back {
            std::fs::rename(&away, &id).unwrap();
            self.held.retry(&self.card);
            assert_eq!(self.on_card().0, Some(5), "with slot on");
            assert_ne!(self.on_card().1, Some(4), "with slot on");
        }
        self.restart_at(place);
    }

    /// No room for a resume state on the card, or some again.
    fn states_blocked(&self, blocked: bool) {
        let dir = self.root().join("States");
        match blocked {
            true => {
                std::fs::remove_dir_all(&dir).unwrap();
                std::fs::write(&dir, b"").unwrap();
            }
            false => std::fs::remove_file(&dir).unwrap(),
        }
    }
}

fn without(sav: bool, state: bool) -> impl FnOnce(&Path) {
    move |root| {
        if sav {
            std::fs::remove_file(root.join("Saves/GBA/Emerald.sav")).unwrap();
        }
        if state {
            std::fs::remove_dir_all(root.join("States")).unwrap();
        }
    }
}

fn give_an_identity(root: &Path) {
    let id = root.join(CARD_ID);
    let _ = std::fs::remove_dir(&id);
    std::fs::write(id, [b'a'; 32]).unwrap();
}

/// Taken back but refused again, then a newer one reaches the card: the older one is over.
#[test]
fn an_older_state_does_not_come_back_over_the_newer_one() {
    for no_sav in [false, true] {
        for read_again in [false, true] {
            let what = format!("no save {no_sav}, identity back {read_again}");
            let mut c = Console::starting(
                |root| {
                    give_an_identity(root);
                    without(no_sav, true)(root);
                },
                true,
            );
            Loss::Unreadable.hits(&c.root());
            assert!(!c.state(6), "{what}: setup");
            std::fs::create_dir_all(c.root().join("States")).unwrap();
            c.states_blocked(true);
            c.restart();
            assert!(!c.held.is_empty(), "{what}: setup, the card took it");
            assert!(!c.state(7), "{what}: setup");
            c.states_blocked(false);
            assert!(c.held.retry(&c.card), "{what}");
            assert_eq!(c.on_card().1, Some(7), "{what}: setup");
            assert_eq!(c.sheltered(), 0, "{what}: the older one is still in the console");
            if read_again {
                give_an_identity(&c.root());
            }
            c.restart();
            assert_eq!(c.on_card().1, Some(7), "{what}: gone back in time");
            assert_eq!(c.said(), [], "{what}");
        }
    }
}

/// The same for the save: nothing is said of one that a newer one replaced.
#[test]
fn an_older_save_is_not_said_missing_once_a_newer_one_landed() {
    let mut c = Console::starting(|root| without(true, true)(root), true);
    Loss::Unreadable.hits(&c.root());
    let sav = |c: &Console, byte| {
        c.held.write(c.job(Some(vec![byte; 32]), Resume::Keep), &c.card).ok
    };
    assert!(!sav(&c, 6), "setup");
    let dir = c.root().join("Saves/GBA");
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, b"").unwrap();
    c.restart();
    assert!(!sav(&c, 7), "setup");
    std::fs::remove_file(&dir).unwrap();
    assert!(c.held.retry(&c.card));
    c.restart();
    assert_eq!(c.on_card().0, Some(7));
    assert_eq!(c.said(), []);
    assert_eq!(c.sheltered(), 0);
}

/// The power goes as the newer one has just landed: the console still has the older one.
#[test]
fn an_older_state_still_in_the_console_gives_way_to_the_newer_one() {
    for loss in Loss::ALL {
        for refusals in 1..=3 {
            let mut c = Console::new();
            assert!(c.state(4), "setup");
            loss.hits(&c.root());
            for turn in 0..refusals {
                assert!(!c.state(6 + turn), "setup");
            }
            persist::write_resume(&c.root(), GBA, MGBA, "Emerald", &[9; 64]).unwrap();
            c.restart();
            let what = format!("{loss:?}, refused {refusals} times");
            assert_eq!(c.on_card(), (Some(1), Some(9)), "{what}: gone back in time");
        }
    }
}

/// A save alone in between, then another resume state.
#[test]
fn an_older_state_gives_way_after_a_save_made_without_it() {
    let mut c = Console::new();
    assert!(c.state(4), "setup");
    Loss::Erased.hits(&c.root());
    c.state(6);
    c.held.write(c.job(Some(vec![5; 32]), Resume::Keep), &c.card);
    c.state(7);
    persist::write_resume(&c.root(), GBA, MGBA, "Emerald", &[9; 64]).unwrap();
    c.restart();
    assert_eq!(c.on_card(), (Some(5), Some(9)), "gone back in time");
}

/// The core did not take the card's resume state: it is copied before another goes over it.
#[test]
fn a_state_no_game_started_from_is_copied_whatever_becomes_of_the_identity() {
    let mut c = Console::new();
    c.held.refused_resume(&c.root(), GBA, MGBA, "Emerald");
    Loss::Erased.hits(&c.root());
    c.state(6);
    c.restart();
    assert_eq!(c.on_card(), (Some(1), Some(6)));
    assert_eq!(c.copies().1, [2]);
    for shut in Shut::ALL {
        for resume in [Resume::Keep, Resume::Write(vec![6; 64])] {
            let state = matches!(resume, Resume::Write(_)).then_some(6);
            let mut c = Console::new();
            c.restart_at(&shut.place(&c));
            c.put_in();
            c.held.refused_resume(&c.root(), GBA, MGBA, "Emerald");
            Loss::Erased.hits(&c.root());
            c.held.write(c.job(Some(vec![5; 32]), resume), &c.card);
            assert_eq!(c.on_card(), (Some(5), state), "{shut:?}");
            assert_eq!(c.copies().1, [2], "{shut:?}");
        }
    }
}

/// A save that a loaded state replaced still gets its copy first.
#[test]
fn a_replaced_save_with_nowhere_else_to_go_is_copied_to_the_card() {
    for shut in Shut::ALL {
        let mut c = Console::new();
        c.restart_at(&shut.place(&c));
        c.put_in();
        c.held.displaced(GBA, "Emerald", vec![vec![7; 32]]);
        Loss::Erased.hits(&c.root());
        c.play(3, 4);
        assert_eq!(c.on_card(), (Some(3), Some(4)), "{shut:?}");
        assert!(!c.held.exposed(), "{shut:?}: nowhere but in memory");
        let copy = |(path, bytes): (PathBuf, Vec<u8>)| {
            path.to_string_lossy().contains("before-load") && bytes == [7; 32]
        };
        assert!(all(&c.root()).into_iter().any(copy), "{shut:?}: no copy");
    }
}

/// Room in the console for the save, not for the resume state: the card has both, and the next
/// start does not take that state for one older than the save.
#[test]
fn a_state_goes_to_the_card_when_only_the_save_fits_in_the_console() {
    fn little_room(_: &Path) -> Space {
        Space { total: 64 << 20, free: (4 << 20) + 4096, largest: None }
    }
    let mut c = Console::new();
    let place = Place { space: little_room, ..c.place(true) };
    c.restart_at(&place);
    c.put_in();
    Loss::Erased.hits(&c.root());
    let resume = Resume::Write(vec![6; 64 << 10]);
    c.held.write(c.job(Some(vec![5; 32]), resume), &c.card);
    assert!(!c.held.exposed(), "nowhere but in memory");
    assert_eq!(c.sheltered(), 1, "setup");
    c.restart_at(&place);
    assert_eq!(c.on_card(), (Some(5), Some(6)));
    assert_eq!(c.copies(), (vec![], vec![]));
}

/// What the card was given is forgotten once its identity is back and it has the newest: that
/// older save put there again is another's doing.
#[test]
fn a_save_given_without_an_identity_is_not_known_for_ever() {
    let mut c = Console::new();
    c.restart_at(&Shut::InMemory.place(&c));
    c.put_in();
    let (id, away) = (c.root().join(CARD_ID), c.d.path().join("id"));
    std::fs::rename(&id, &away).unwrap();
    c.play(3, 4);
    std::fs::rename(&away, &id).unwrap();
    assert!(c.play(5, 6), "setup");
    let _ = std::fs::remove_dir_all(c.root().join("Backups"));
    std::fs::write(c.root().join("Backups"), b"").unwrap();
    c.play(0, 7);
    assert!(!c.held.is_empty(), "setup: the card took it");
    persist::write_sav(&c.root(), GBA, "Emerald", &[3; 32]).unwrap();
    std::fs::remove_file(c.root().join("Backups")).unwrap();
    c.held.retry(&c.card);
    assert_eq!(c.on_card().0, Some(3), "written over");
}

/// Nothing can be kept in the console: the card still has the very save the game was refused
/// over, so it takes the game rather than have it lost at the power off.
#[test]
fn a_game_with_nowhere_else_to_go_is_written_to_its_card() {
    for shut in Shut::ALL {
        grid(|what, loss, had, gives| {
            let what = format!("{shut:?}, {what}");
            let mut c = Console::starting(
                |root| {
                    give_an_identity(root);
                    without(!had.0, !had.1)(root);
                },
                true,
            );
            let place = shut.place(&c);
            c.restart_at(&place);
            c.put_in();
            loss.hits(&c.root());
            for turn in [3, 5] {
                let resume = match gives.1 {
                    true => Resume::Write(vec![turn + 1; 64]),
                    false => Resume::Keep,
                };
                c.held.write(c.job(gives.0.then(|| vec![turn; 32]), resume), &c.card);
                assert!(!c.held.exposed(), "{what}, turn {turn}: nowhere but in memory");
                assert_eq!(c.cause(), "card error", "{what}, turn {turn}");
            }
            c.restart_at(&place);
            let (sav, state) = c.on_card();
            if gives.0 {
                assert_eq!(sav, Some(5), "{what}: the save");
                // An older state would bring the save before it back.
                assert_eq!(state, gives.1.then_some(6), "{what}: the resume state");
            }
            if gives.1 {
                assert_eq!(state, Some(6), "{what}: the resume state");
            }
            assert_eq!(c.said(), [], "{what}");
            assert_eq!(c.copies(), (vec![], vec![]), "{what}: copied over its own");
        });
    }
}

/// The identity reads again, or the first card is back: what was held goes on from there.
#[test]
fn a_game_written_without_an_identity_goes_on_once_it_is_back() {
    for shut in Shut::ALL {
        let mut c = Console::new();
        c.restart_at(&shut.place(&c));
        c.put_in();
        let (id, away) = (c.root().join(CARD_ID), c.d.path().join("id"));
        std::fs::rename(&id, &away).unwrap();
        c.play(3, 4);
        assert_eq!(c.on_card(), (Some(3), Some(4)), "{shut:?}");
        std::fs::rename(&away, &id).unwrap();
        assert!(c.play(5, 6), "{shut:?}: taken for another card");
        c.all_landed(5, 6);
        assert_eq!(c.copies().0, Vec::<u8>::new(), "{shut:?}: it gave way");
    }
}

/// Another card without an identity: one with its own save is left alone, one without the game
/// takes a copy, and the first card gets it all once it is back.
#[test]
fn a_game_with_nowhere_else_to_go_still_waits_for_its_own_card() {
    for shut in Shut::ALL {
        for id in [Id::Missing, Id::Damaged, Id::Unreadable] {
            let mut c = Console::new();
            c.restart_at(&shut.place(&c));
            c.put_in();
            c.swap(id);
            let before = all(&c.root());
            assert!(!c.play(3, 4) && !c.held.retry(&c.card));
            assert!(all(&c.root()) == before, "{shut:?}, {id:?}: the other card was written");
            assert_eq!(c.cause(), "don't turn off", "{shut:?}, {id:?}");
            c.put_back("first");
            c.all_landed(3, 4);
        }
        let mut c = Console::starting(without(true, true), true);
        c.restart_at(&shut.place(&c));
        c.put_in();
        c.pull_out("first");
        c.insert_new();
        c.play(3, 4);
        assert!(!c.held.exposed(), "{shut:?}");
        c.play(5, 6);
        c.put_back("first");
        c.all_landed(5, 6);
    }
}

/// A resume state of the game is there, not the one the first card had, and no save on either:
/// that is another card, and nothing goes over it.
fn with_a_state_on_another_card(shut: Option<Shut>) -> Console {
    let mut c = Console::starting(without(true, false), true);
    if let Some(shut) = shut {
        c.restart_at(&shut.place(&c));
        c.put_in();
    }
    assert!(c.state(4), "setup");
    c.pull_out("first");
    c.insert_new();
    persist::write_resume(&c.root(), GBA, MGBA, "Emerald", &[8; 64]).unwrap();
    assert!(!c.state(6), "setup");
    c
}

#[test]
fn a_state_of_another_card_is_not_written_over() {
    for shut in Shut::ALL {
        let c = with_a_state_on_another_card(Some(shut));
        assert_eq!(c.on_card(), (None, Some(8)), "{shut:?}: written over");
        c.put_back("first");
        assert!(c.held.retry(&c.card));
        assert_eq!(c.on_card(), (None, Some(6)), "{shut:?}");
    }
}

#[test]
fn a_state_of_another_card_is_not_written_over_at_the_next_start() {
    let mut c = with_a_state_on_another_card(None);
    c.restart();
    assert_eq!(c.on_card(), (None, Some(8)), "written over");
    assert_eq!(c.copies().1, [6]);
    assert_eq!(c.said(), in_backups());
    c.put_back("first");
    c.restart();
    assert_eq!(c.on_card(), (None, Some(6)), "its own card");
}

/// The core writes its own save on the card, whatever slot knows of the card: that save is no
/// sign of another one while the resume state there is still the one slot wrote last.
#[test]
fn a_save_the_core_wrote_does_not_part_the_state_from_its_card() {
    for loss in Loss::ALL {
        for last in [5, 6] {
            let mut c = Console::new();
            assert!(c.state(4), "setup");
            loss.hits(&c.root());
            for turn in 5..=last {
                persist::write_sav(&c.root(), GBA, "Emerald", &[turn; 32]).unwrap();
                assert!(!c.state(turn + 10), "setup");
            }
            c.restart();
            assert_eq!(c.on_card(), (Some(last), Some(last + 10)), "{loss:?}");
            assert_eq!(c.said(), [], "{loss:?}");
            assert_eq!(c.sheltered(), 0, "{loss:?}");
        }
    }
}

/// The same with nothing kept in the console.
#[test]
fn a_save_the_core_wrote_does_not_keep_the_state_off_its_card() {
    for shut in Shut::ALL {
        let mut c = Console::new();
        c.restart_at(&shut.place(&c));
        c.put_in();
        assert!(c.state(4), "setup");
        Loss::Erased.hits(&c.root());
        for turn in [5, 6] {
            persist::write_sav(&c.root(), GBA, "Emerald", &[turn; 32]).unwrap();
            c.state(turn + 10);
            assert_eq!(c.on_card(), (Some(turn), Some(turn + 10)), "{shut:?}");
            assert!(!c.held.exposed(), "{shut:?}");
        }
    }
}

/// The card got a new identity and refused the save under it: from there on it is known by
/// that one, and a card never seen does not pass for it.
#[test]
fn a_card_with_its_new_identity_is_not_taken_for_a_new_card() {
    let mut c = Console::starting(without(true, true), true);
    Loss::Erased.hits(&c.root());
    assert!(!c.held.write(c.job(Some(vec![5; 32]), Resume::Keep), &c.card).ok, "setup");
    let dir = c.root().join("Saves/GBA");
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, b"").unwrap();
    c.restart();
    assert!(!c.held.is_empty(), "setup: the card took it");
    c.pull_out("first");
    c.insert_new();
    c.restart();
    assert_eq!(c.on_card().0, None, "given to a card never seen");
    assert_eq!(c.copies().0, [5]);
    c.put_back("first");
    std::fs::remove_file(&dir).unwrap();
    c.restart();
    assert_eq!(c.on_card().0, Some(5), "its own card");
}

/// The same with slot still running: the card is known again as it refuses the save.
#[test]
fn a_card_known_again_as_it_refuses_is_not_taken_for_a_new_card() {
    let mut c = Console::starting(without(true, true), true);
    let (id, away) = (c.root().join(CARD_ID), c.d.path().join("id"));
    std::fs::rename(&id, &away).unwrap();
    assert!(!c.held.write(c.job(Some(vec![5; 32]), Resume::Keep), &c.card).ok, "setup");
    std::fs::rename(&away, &id).unwrap();
    let dir = c.root().join("Saves/GBA");
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, b"").unwrap();
    assert!(!c.held.retry(&c.card), "setup");
    c.pull_out("first");
    c.insert_new();
    c.restart();
    assert_eq!(c.on_card().0, None, "given to a card never seen");
}

/// Two cards with the same save. What one refused, known by its identity, is not given to the
/// other because that one's does not read as slot starts.
#[test]
fn a_save_of_a_known_card_waits_when_the_identity_there_does_not_read() {
    let mut c = Console::new();
    std::fs::write(c.root().join("Backups"), b"").unwrap();
    // Refused by a card that says which it is: the blank save wants a copy of the card's.
    assert!(!c.play(0, 6) || !c.held.is_empty(), "setup");
    assert!(!c.held.is_empty(), "setup: the card took it");
    c.pull_out("first");
    c.insert_new();
    persist::write_sav(&c.root(), GBA, "Emerald", &[1; 32]).unwrap();
    Id::Unreadable.give(&c.root());
    c.restart();
    assert_eq!(c.on_card().0, Some(1), "given to the other card");
    assert_eq!(c.said(), in_backups());
    c.put_back("first");
    std::fs::remove_file(c.root().join("Backups")).unwrap();
    c.restart();
    assert_eq!(c.on_card().0, Some(0), "its own card");
}

/// Nothing says which state came first: the card's is copied, and that is said.
#[test]
fn a_card_state_written_over_at_the_start_is_said() {
    let mut c = Console::new();
    let place = c.place(true);
    let (mut shelter, _) = Shelter::open(&place, &c.root());
    let was = Some(Some(crate::save_shelter::print(&[1; 32])));
    assert_eq!(shelter.keep(&[Kept { was, ..kept(Kind::Resume(MGBA), 6) }]), [true]);
    c.restart();
    assert_eq!(c.on_card(), (Some(1), Some(6)));
    assert_eq!(c.copies().1, [2]);
    assert_eq!(c.said(), in_backups());
    c.restart();
    assert_eq!(c.said(), [], "said again");
}

/// Still owed a copy, the save waits, and it goes on from the one the card was given before.
#[test]
fn a_save_that_waits_goes_over_the_one_given_without_an_identity() {
    for shut in Shut::ALL {
        let mut c = Console::new();
        c.restart_at(&shut.place(&c));
        c.put_in();
        let (id, away) = (c.root().join(CARD_ID), c.d.path().join("id"));
        std::fs::rename(&id, &away).unwrap();
        c.play(3, 4);
        let _ = std::fs::remove_dir_all(c.root().join("Backups"));
        std::fs::write(c.root().join("Backups"), b"").unwrap();
        c.held.displaced(GBA, "Emerald", vec![vec![7; 32]]);
        c.play(5, 6);
        assert_eq!(c.on_card().0, Some(3), "{shut:?}: written before the copy");
        std::fs::remove_file(c.root().join("Backups")).unwrap();
        std::fs::rename(&away, &id).unwrap();
        c.all_landed(5, 6);
        assert_eq!(c.copies(), (vec![], vec![]), "{shut:?}: it gave way");
    }
}

/// A save made without a resume state: the state from before it, held as well, would undo it.
#[test]
fn a_save_alone_is_not_undone_by_the_state_held_before_it() {
    for back in [false, true] {
        let mut c = Console::new();
        let place = c.place(true);
        c.save_alone(&place, back);
        assert_eq!(c.on_card(), (Some(5), None), "back {back}");
        assert_eq!(c.sheltered(), 0, "back {back}");
    }
}

/// The same, the card given both as nothing could be kept in the console.
#[test]
fn a_save_alone_is_not_undone_by_the_state_given_before_it() {
    for shut in Shut::ALL {
        for back in [false, true] {
            let mut c = Console::new();
            let place = shut.place(&c);
            c.save_alone(&place, back);
            assert_eq!(c.on_card(), (Some(5), None), "{shut:?}, back {back}");
        }
    }
}
