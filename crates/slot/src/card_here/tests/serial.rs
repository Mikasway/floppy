//! A card is told by its name, or by the number its maker gave it. The numbers here are made up.

use super::*;
use crate::server::space::Space;

const MGBA: Core = Core::Mgba;

fn no_room(_: &Path) -> Space {
    Space { total: 64 << 20, free: 1 << 20, largest: None }
}

/// What the shelter has against it, if anything.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shelf {
    Sound,
    InMemory,
    Full,
}

impl Shelf {
    const ALL: [Shelf; 3] = [Shelf::Sound, Shelf::InMemory, Shelf::Full];

    fn place(self, c: &Console) -> Place {
        match self {
            Shelf::Sound => c.place(true),
            Shelf::InMemory => c.place(false),
            Shelf::Full => Place { space: no_room, ..c.place(true) },
        }
    }
}

fn number(root: &Path, digit: char) {
    std::fs::write(root.join("number"), String::from(digit).repeat(32)).unwrap();
}

/// A card with the number `digit`, a save and a resume state in it.
fn console(digit: char) -> Console {
    Console::starting(|root| number(root, digit), true)
}

/// Every file of the shelter.
fn files(c: &Console) -> Vec<PathBuf> {
    let dir = std::fs::read_dir(c.place(true).dir);
    dir.map_or(Vec::new(), |d| d.map(|e| e.unwrap().path()).collect())
}

fn name(root: &Path) -> Option<String> {
    read_id(root).unwrap_or(None)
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
        if persist::read_resume(&root, GBA, MGBA, "Emerald").unwrap().is_some() {
            self.held.read_resume(&root, GBA, MGBA, "Emerald", Ok(()), &self.card);
        }
    }

    /// The card reads and takes neither a save nor a resume state: 0 and 6 are held.
    fn refuse(&self) {
        // The blank save wants a copy of the card's first.
        let _ = std::fs::remove_dir_all(self.root().join("Backups"));
        std::fs::write(self.root().join("Backups"), b"").unwrap();
        std::fs::remove_dir_all(self.root().join("States")).unwrap();
        std::fs::write(self.root().join("States"), b"").unwrap();
        assert!(!self.play(0, 6), "setup: the card took them");
        assert!(!self.held.exposed(), "setup: nowhere but in memory");
        assert_eq!(self.sheltered(), 2, "setup");
    }

    fn takes_again(&self) {
        for dir in ["Backups", "States"] {
            std::fs::remove_file(self.root().join(dir)).unwrap();
        }
    }

    fn save(&self, sav: u8) -> bool {
        self.held.write(self.job(Some(vec![sav; 32]), Resume::Keep), &self.card).ok
    }
}

fn marks(name: Option<char>, serial: Option<char>) -> Marks {
    let of = |c: char| String::from(c).repeat(32);
    Marks { name: name.map(of), serial: serial.and_then(|c| Serial::of(&of(c))) }
}

/// Every pair of names and numbers, each there or not, the same or not.
#[test]
fn a_card_is_told_by_both_marks_while_running_and_by_its_name_first_at_the_start() {
    let all = [None, Some('a'), Some('b')];
    for (n, s) in [None, Some('a')].iter().flat_map(|n| [None, Some('a')].map(|s| (*n, s))) {
        for (n2, s2) in all.iter().flat_map(|n| all.map(|s| (*n, s))) {
            let agree = |a: Option<char>, b: Option<char>| Some(a? == b?);
            let (by_name, by_serial) = (agree(n, n2), agree(s, s2));
            let none = if (n, s) == (None, None) { Same::Never } else { Same::Lost };
            let running = match (by_name, by_serial) {
                (Some(false), _) | (_, Some(false)) => Same::Another,
                (None, None) => none,
                _ => Same::Its,
            };
            let start = match (by_name, by_serial) {
                (Some(true), _) | (None, Some(true)) => Same::Its,
                (None, None) => none,
                _ => Same::Another,
            };
            let (then, now) = (marks(n, s), marks(n2, s2));
            let what = format!("{n:?} {s:?} then {n2:?} {s2:?}");
            assert_eq!(same(&then, &now, When::Running), running, "running, {what}");
            assert_eq!(same(&then, &now, When::Start), start, "start, {what}");
        }
    }
}

#[test]
fn a_number_that_says_nothing_is_none() {
    let good = "0a1B".repeat(8);
    assert!(Serial::of(&format!("{good}\n")).is_some());
    assert!(Serial::of(&good) == Serial::of(&good.to_lowercase()));
    let zeros = "0".repeat(32);
    let bad = ["", "\n", &zeros, &good[1..], &format!("{good}0"), &"zz".repeat(16)];
    for read in bad {
        assert!(Serial::of(read).is_none(), "{read:?}");
    }
}

/// A partition is a folder of its card, a card without any is the folder itself.
#[test]
fn a_number_is_found_from_a_partition_or_the_whole_card() {
    let d = tempfile::tempdir().unwrap();
    let card = d.path().join("block/card");
    std::fs::create_dir_all(card.join("part")).unwrap();
    assert!(serial_at(&card.join("part")).is_none());
    std::fs::create_dir_all(card.join("device")).unwrap();
    std::fs::write(card.join("device/cid"), format!("{}\n", "ab".repeat(16))).unwrap();
    let it = Serial::of(&"ab".repeat(16));
    assert!(serial_at(&card.join("part")) == it && serial_at(&card) == it);
    // An empty one hides nothing.
    std::fs::create_dir_all(d.path().join("block/device")).unwrap();
    std::fs::write(d.path().join("block/device/cid"), "\n").unwrap();
    assert!(serial_at(&card) == it);
}

/// Neither as it is nor in what is kept: it names one card somebody owns.
#[test]
fn the_number_is_not_written_as_it_is() {
    let c = console('d');
    c.refuse();
    let raw = "d".repeat(32);
    let kept = files(&c);
    assert_eq!(kept.len(), 2);
    for file in kept {
        let bytes = std::fs::read(file).unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert!(!text.contains(&raw));
        assert!(text.contains("disk:"), "setup: it says nothing of the number");
    }
}

/// Whatever becomes of its name, and of the shelter, the card takes its own at once and nothing
/// is said, then as at each start after.
#[test]
fn a_game_goes_on_when_the_card_loses_its_name() {
    for shelf in Shelf::ALL {
        grid(|what, loss, had, gives| {
            let what = format!("{shelf:?}, {what}");
            let mut c = Console::starting(
                |root| {
                    number(root, 'a');
                    std::fs::write(root.join(CARD_ID), [b'c'; 32]).unwrap();
                    if !had.0 {
                        std::fs::remove_file(root.join("Saves/GBA/Emerald.sav")).unwrap();
                    }
                    if !had.1 {
                        std::fs::remove_dir_all(root.join("States")).unwrap();
                    }
                },
                true,
            );
            let place = shelf.place(&c);
            c.restart_at(&place);
            c.put_in();
            loss.hits(&c.root());
            for turn in [3, 5] {
                let resume = match gives.1 {
                    true => Resume::Write(vec![turn + 1; 64]),
                    false => Resume::Keep,
                };
                let job = c.job(gives.0.then(|| vec![turn; 32]), resume);
                assert!(c.held.write(job, &c.card).ok, "{what}, turn {turn}: refused");
            }
            let sav = if gives.0 { Some(5) } else { had.0.then_some(1) };
            let state = if gives.1 { Some(6) } else { had.1.then_some(2) };
            for start in 0..3 {
                assert_eq!(c.on_card(), (sav, state), "{what}, start {start}");
                assert!(c.held.is_empty() && !c.card.failing(), "{what}, start {start}");
                assert_eq!(c.said(), [], "{what}, start {start}");
                assert_eq!(c.copies(), (vec![], vec![]), "{what}, start {start}");
                assert_eq!(c.sheltered(), 0, "{what}, start {start}");
                c.restart_at(&place);
            }
        });
    }
}

/// Held as the card lost its name: both are back at the next start, under the name it had.
#[test]
fn what_waits_gives_the_card_its_name_back() {
    for loss in Loss::ALL {
        let mut c = console('a');
        let before = name(&c.root()).unwrap();
        c.refuse();
        loss.hits(&c.root());
        c.takes_again();
        c.restart();
        assert_eq!(c.on_card(), (Some(0), Some(6)), "{loss:?}");
        assert_eq!((c.said(), c.sheltered()), (vec![], 0), "{loss:?}");
        // One that does not read may be there still: it is not written over.
        let after = (loss != Loss::Unreadable).then_some(before);
        assert_eq!(name(&c.root()), after, "{loss:?}");
    }
}

/// Kept as the card had no name that read, so under its number alone.
fn kept_by_number(c: &mut Console) {
    Loss::Unreadable.hits(&c.root());
    c.restart();
    c.put_in();
    c.refuse();
    for file in files(c) {
        let text = String::from_utf8_lossy(&std::fs::read(file).unwrap()).into_owned();
        assert!(text.contains("\ncard -\n"), "setup: kept under a name");
    }
    std::fs::remove_dir(c.root().join(CARD_ID)).unwrap();
}

/// The card has the number and no name: it is known, gets its own, and only then a new name.
#[test]
fn a_card_known_by_its_number_alone_gets_its_own_then_a_name() {
    let mut c = console('a');
    kept_by_number(&mut c);
    // Cut before anything is back on the card.
    let (mut shelter, opened) = Shelter::open(&c.place(true), &c.root());
    assert_eq!(opened.kept.len(), 2, "not known");
    assert_eq!(name(&c.root()), None, "named before it has its own");
    drop(opened);
    assert!(shelter.name_the_card().is_some());
    std::fs::remove_file(c.root().join(CARD_ID)).unwrap();
    c.takes_again();
    c.restart();
    assert_eq!(c.on_card(), (Some(0), Some(6)));
    assert!(name(&c.root()).is_some(), "still without a name");
    assert_eq!((c.said(), c.sheltered()), (vec![], 0));
    let given = name(&c.root());
    c.restart();
    assert_eq!(name(&c.root()), given, "another at each start");
}

/// The same, its name back instead: what was kept under the number is still its own.
#[test]
fn a_name_that_reads_again_does_not_hide_what_was_kept_by_number() {
    let mut c = console('a');
    kept_by_number(&mut c);
    std::fs::write(c.root().join(CARD_ID), [b'c'; 32]).unwrap();
    // With no room for others in the console, they are as safe as they were.
    c.restart_at(&Shelf::Full.place(&c));
    assert!(!c.held.is_empty() && !c.held.exposed(), "said not to be safe");
    // Refused again: one file for each all the same.
    c.restart();
    assert!(!c.play(0, 6));
    assert_eq!(c.sheltered(), 2, "twice in the console");
    c.takes_again();
    c.restart();
    assert_eq!(c.on_card(), (Some(0), Some(6)));
    assert_eq!((c.said(), c.sheltered()), (vec![], 0));
}

/// The shelter is in memory, or not all of it reads: a new name would part the card from what
/// waits for it.
#[test]
fn a_card_gets_no_new_name_while_the_shelter_is_not_all_there() {
    for whole in [false, true] {
        let mut c = console('a');
        c.refuse();
        Loss::Erased.hits(&c.root());
        let (dir, away) = (c.place(true).dir, c.d.path().join("away"));
        std::fs::rename(&dir, &away).unwrap();
        match whole {
            // The partition is not there: a folder in memory in its place.
            true => c.restart_at(&c.place(false)),
            false => {
                std::fs::write(&dir, b"").unwrap();
                c.restart();
                std::fs::remove_file(&dir).unwrap();
                std::fs::create_dir_all(dir.join("one.save/sector")).unwrap();
                c.restart();
                std::fs::remove_dir_all(&dir).unwrap();
            }
        }
        assert_eq!(name(&c.root()), None, "in memory {whole}: given a new name");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&away, &dir).unwrap();
        c.takes_again();
        c.restart();
        assert_eq!(c.on_card(), (Some(0), Some(6)), "in memory {whole}");
    }
}

/// Another card gets a copy, never what waits, and the first one still gets all of it.
#[test]
fn a_copy_on_another_card_does_not_end_the_wait() {
    // Known to the console, or never seen: that one may be the first card, all told.
    for known in [true, false] {
        let mut c = console('a');
        c.refuse();
        c.swap(if known { Id::Own } else { Id::Missing });
        number(&c.root(), 'b');
        for _ in 0..2 {
            c.restart();
            assert_eq!(c.on_card(), (Some(9), Some(8)), "known {known}: written");
            let states = if known { vec![] } else { vec![6] };
            assert_eq!(c.copies(), (vec![0], states), "known {known}");
        }
        // Taken away by whoever has it, that copy is not made again.
        std::fs::remove_dir_all(c.root().join("Backups")).unwrap();
        c.restart();
        assert_eq!(c.copies(), (vec![], vec![]), "known {known}: made again");
        assert_eq!(c.sheltered(), 2, "known {known}: it no longer waits");
        c.put_back("first");
        c.takes_again();
        // Its number is still in there, not the other one's.
        Loss::Erased.hits(&c.root());
        c.restart();
        assert_eq!(c.on_card(), (Some(0), Some(6)), "known {known}");
        assert_eq!(c.sheltered(), 0, "known {known}");
    }
}

/// What lands on a card without its name leaves the console, and does not come back later.
#[test]
fn what_landed_without_a_name_does_not_come_back_over_the_next() {
    for loss in Loss::ALL {
        let mut c = console('a');
        c.refuse();
        loss.hits(&c.root());
        c.takes_again();
        c.all_landed(0, 6);
        assert!(c.play(7, 8), "{loss:?}");
        c.restart();
        assert_eq!(c.on_card(), (Some(7), Some(8)), "{loss:?}");
        assert_eq!(c.said(), [], "{loss:?}");
    }
}

/// The same name on another number: a copy of the card, played elsewhere since.
#[test]
fn a_clone_put_in_with_the_game_on_is_not_written() {
    let c = console('a');
    let id = name(&c.root()).unwrap();
    c.swap(Id::Missing);
    number(&c.root(), 'b');
    std::fs::write(c.root().join(CARD_ID), id).unwrap();
    let before = all(&c.root());
    assert!(!c.play(3, 4) && !c.held.retry(&c.card));
    assert!(all(&c.root()) == before, "written");
    assert_eq!(c.cause(), "wrong card");
    c.put_back("first");
    c.all_landed(3, 4);
}

/// Another card without a name is told by its number, and is not one that cannot be read.
#[test]
fn another_card_without_a_name_is_told_by_its_number() {
    for id in Id::ALL {
        let c = console('a');
        c.swap(id);
        number(&c.root(), 'b');
        let before = all(&c.root());
        assert!(!c.play(3, 4));
        assert!(all(&c.root()) == before, "{id:?}: written");
        assert_eq!(c.cause(), "wrong card", "{id:?}");
        c.put_back("first");
        c.all_landed(3, 4);
    }
}

/// The number no longer reads and the name does, or neither.
#[test]
fn a_number_that_no_longer_reads_leaves_the_card_to_its_name() {
    let c = console('a');
    std::fs::remove_file(c.root().join("number")).unwrap();
    assert!(c.play(3, 4));
    let (id, away) = (c.root().join(CARD_ID), c.d.path().join("id"));
    std::fs::rename(&id, &away).unwrap();
    assert!(!c.play(5, 6));
    assert_eq!((c.on_card(), c.cause()), ((Some(3), Some(4)), "card error"));
    std::fs::rename(&away, &id).unwrap();
    c.all_landed(5, 6);
}

/// Its files moved to a bigger card, with its name or without it.
#[test]
fn a_card_copied_to_a_bigger_one_gets_its_own_by_its_name() {
    for with_name in [true, false] {
        let mut c = console('a');
        c.refuse();
        c.takes_again();
        number(&c.root(), 'b');
        if !with_name {
            Loss::Erased.hits(&c.root());
        }
        c.restart();
        if with_name {
            assert_eq!(c.on_card(), (Some(0), Some(6)));
            assert_eq!((c.said(), c.sheltered()), (vec![], 0));
        } else {
            assert_eq!(c.on_card(), (Some(1), None), "taken for the first card");
            assert_eq!(c.copies(), (vec![0], vec![6]));
            assert_eq!(c.said(), in_backups());
            c.restart();
            assert_eq!(c.said(), [], "said again");
        }
    }
}

/// The card's resume state was known to be older than its save. Not known any more, the card
/// is not left with it, unless its save is another.
#[test]
fn a_state_too_old_is_not_loaded_on_a_card_no_longer_known() {
    for (sav, goes) in [(1, true), (9, false)] {
        for waits in [false, true] {
            let mut c = Console::new();
            let was = Some(Some(crate::save_shelter::print(&[1; 32])));
            let word = Kept {
                was,
                ahead: vec![MGBA],
                bytes: Default::default(),
                ..kept(Kind::Unseen(MGBA), 0)
            };
            let mut all = vec![word];
            // The save it is older than did not reach the card: it goes with the one there.
            all.extend(waits.then(|| Kept { was, ..kept(Kind::Sav, 5) }));
            let (mut shelter, _) = Shelter::open(&c.place(true), &c.root());
            assert!(shelter.keep(&all).into_iter().all(|safe| safe), "setup");
            Loss::Erased.hits(&c.root());
            persist::write_sav(&c.root(), GBA, "Emerald", &[sav; 32]).unwrap();
            c.restart();
            let what = format!("save {sav}, another waits {waits}");
            let state = (!goes || waits).then_some(2);
            assert_eq!(c.on_card(), (Some(sav), state), "{what}");
            let copies = if state.is_none() { vec![2] } else { vec![] };
            assert_eq!(c.copies().1, copies, "{what}");
        }
    }
}

/// Nothing ever told the card: it is written as it always was, and what waits is not put on it.
#[test]
fn a_card_nothing_ever_told_is_written_and_given_nothing() {
    let mut c = Console::new();
    c.refuse();
    c.takes_again();
    Loss::Unreadable.hits(&c.root());
    for turn in [3, 5] {
        c.restart();
        assert_ne!(c.on_card().0, Some(0), "given what may be another's");
        c.put_in();
        assert!(c.play(turn, turn + 1), "turn {turn}: refused");
        assert_eq!(c.on_card(), (Some(turn), Some(turn + 1)));
        assert_eq!(c.sheltered(), 2, "turn {turn}");
    }
}

/// Formatted since, it has the number and no save: what waited is not lost, and is said.
#[test]
fn a_card_formatted_since_does_not_lose_what_waited() {
    let mut c = console('a');
    c.refuse();
    std::fs::remove_dir_all(c.root()).unwrap();
    c.insert_new();
    number(&c.root(), 'a');
    c.restart();
    assert_eq!(c.on_card(), (None, None), "over a card emptied since");
    assert_eq!(c.copies(), (vec![0], vec![6]));
    assert_eq!(c.said(), in_backups());
    c.put_in();
    assert!(c.play(3, 4));
}

/// The number is noted in a file kept before there was one, without making room for it.
#[test]
fn a_file_kept_without_the_number_gets_it_once() {
    for room in [true, false] {
        let mut c = Console::new();
        c.refuse();
        number(&c.root(), 'a');
        let mut place = c.place(true);
        if !room {
            place.space = no_room;
        }
        let noted = |c: &Console| {
            let has = |f: &PathBuf| {
                String::from_utf8_lossy(&std::fs::read(f).unwrap()).contains("disk:")
            };
            files(c).iter().filter(|f| has(f)).count()
        };
        assert_eq!(noted(&c), 0, "setup");
        c.restart_at(&place);
        assert_eq!(noted(&c), if room { 2 } else { 0 });
        assert!(!c.held.exposed(), "room {room}: said not to be safe");
        assert_eq!(c.sheltered(), 2);
        Loss::Erased.hits(&c.root());
        c.takes_again();
        if room {
            c.restart();
            assert_eq!(c.on_card(), (Some(0), Some(6)));
        }
    }
}

/// The power goes as both have just landed, the console still has them.
#[test]
fn a_cut_after_the_card_has_its_own_changes_nothing() {
    let mut c = console('a');
    c.refuse();
    Loss::Erased.hits(&c.root());
    c.takes_again();
    std::fs::write(c.root().join("Saves/GBA/Emerald.sav"), [0; 32]).unwrap();
    persist::write_resume(&c.root(), GBA, MGBA, "Emerald", &[6; 64]).unwrap();
    c.restart();
    assert_eq!(c.on_card(), (Some(0), Some(6)));
    assert_eq!((c.said(), c.copies(), c.sheltered()), (vec![], (vec![], vec![]), 0));
}

/// A computer put another save there with the game on: it is copied before the game's goes over
/// it, and without that copy it stays.
#[test]
fn a_save_put_there_with_the_game_on_is_copied_first() {
    for held in [false, true] {
        let c = console('a');
        if held {
            c.refuse();
            c.takes_again();
        }
        persist::write_sav(&c.root(), GBA, "Emerald", &[9; 32]).unwrap();
        let _ = std::fs::remove_dir_all(c.root().join("Backups"));
        std::fs::write(c.root().join("Backups"), b"").unwrap();
        assert!(!c.save(5), "held {held}");
        assert_eq!(c.on_card().0, Some(9), "held {held}: lost without a copy");
        std::fs::remove_file(c.root().join("Backups")).unwrap();
        assert!(c.save(6), "held {held}");
        assert_eq!(c.on_card().0, Some(6), "held {held}");
        assert!(c.copies().0.contains(&9), "held {held}: no copy");
        // The game's own needs none.
        let copies = c.copies();
        assert!(c.save(7));
        assert_eq!(c.copies(), copies, "held {held}: its own copied");
    }
}

/// Two names were given to one card by two consoles: neither is picked, both are copied.
#[test]
fn two_names_for_one_number_are_not_chosen_between() {
    let mut c = console('a');
    c.refuse();
    // As it would be had another console named it since.
    let other = marks(Some('e'), Some('a'));
    std::fs::write(c.root().join(CARD_ID), other.name.unwrap()).unwrap();
    let (mut shelter, _) = Shelter::open(&c.place(true), &c.root());
    let was = Some(Some(crate::save_shelter::print(&[1; 32])));
    assert_eq!(shelter.keep(&[Kept { was, ..kept(Kind::Sav, 5) }]), [true]);
    Loss::Erased.hits(&c.root());
    c.takes_again();
    c.restart();
    assert_eq!(c.on_card().0, Some(1), "one was picked");
    let mut copies = c.copies();
    copies.0.sort();
    assert_eq!(copies, (vec![0, 5], vec![6]));
}

/// The copy a card never seen is owed is refused: it stays without a name until it has it.
#[test]
fn a_refused_copy_is_made_at_a_later_start() {
    let mut c = console('a');
    c.refuse();
    c.swap(Id::Missing);
    number(&c.root(), 'b');
    std::fs::write(c.root().join("Backups"), b"").unwrap();
    for _ in 0..2 {
        c.restart();
        assert_eq!(c.said(), [(Some("Emerald.sav".into()), "card error")]);
        assert_eq!(name(&c.root()), None);
        // Its own are safe in the console all the same.
        c.put_in();
        std::fs::remove_dir_all(c.root().join("States")).unwrap();
        std::fs::write(c.root().join("States"), b"").unwrap();
        c.play(9, 7);
        assert!(!c.held.exposed(), "nowhere but in memory");
        std::fs::remove_file(c.root().join("States")).unwrap();
        c.held.retry(&c.card);
    }
    std::fs::remove_file(c.root().join("Backups")).unwrap();
    c.restart();
    assert_eq!(c.copies(), (vec![0], vec![6]));
    assert_eq!(c.said(), in_backups());
    assert!(name(&c.root()).is_some());
}

/// Said to have landed as the card went out: it leaves the console once the card is seen to
/// have it, and only then.
#[test]
fn a_file_is_let_go_once_the_card_is_back_with_what_it_held() {
    for landed in [true, false] {
        let c = console('a');
        let was = Some(Some(crate::save_shelter::print(&[1; 32])));
        let (mut shelter, _) = Shelter::open(&c.place(true), &c.root());
        assert_eq!(shelter.keep(&[Kept { was, ..kept(Kind::Sav, 7) }]), [true]);
        c.pull_out("first");
        shelter.keep(&[]);
        assert_eq!(c.sheltered(), 1, "let go without a card");
        c.put_back("first");
        if landed {
            persist::write_sav(&c.root(), GBA, "Emerald", &[7; 32]).unwrap();
        }
        shelter.keep(&[]);
        assert_eq!(c.sheltered(), usize::from(!landed), "landed {landed}");
    }
}

/// A card with no room for its name is still known by its number, and another is not taken for
/// it.
#[test]
fn a_card_that_can_take_no_name_is_still_told_from_another() {
    let mut c = console('a');
    c.refuse();
    std::fs::remove_dir_all(c.root().join("Config")).unwrap();
    std::fs::write(c.root().join("Config"), b"").unwrap();
    c.takes_again();
    for turn in [3, 5] {
        c.restart();
        assert_eq!((c.said(), c.sheltered()), (vec![], 0), "turn {turn}");
        c.put_in();
        assert!(c.play(turn, turn + 1), "turn {turn}: refused");
    }
    c.swap(Id::Missing);
    number(&c.root(), 'b');
    let before = all(&c.root());
    assert!(!c.play(7, 8) && !c.held.exposed());
    assert!(all(&c.root()) == before, "the other card was written");
    c.put_back("first");
    c.all_landed(7, 8);
}

/// The number did not read at one start: what it was known by is not forgotten.
#[test]
fn a_number_that_does_not_read_once_stays_noted() {
    for changed in [false, true] {
        let mut c = console('a');
        c.refuse();
        std::fs::remove_file(c.root().join("number")).unwrap();
        c.restart();
        // Both files change: neither may lose the number.
        let (sav, state) = if changed { (0xff, 8) } else { (0, 6) };
        if changed {
            assert!(!c.play(sav, state));
        }
        number(&c.root(), 'a');
        Loss::Erased.hits(&c.root());
        c.takes_again();
        c.restart();
        assert_eq!(c.on_card(), (Some(sav), Some(state)), "changed {changed}");
    }
}

/// Two files for one save, one by the number and one by the name: the name's comes back, the
/// other is copied.
#[test]
fn of_two_files_for_one_save_the_named_one_comes_back() {
    let mut c = console('a');
    kept_by_number(&mut c);
    std::fs::write(c.root().join(CARD_ID), [b'c'; 32]).unwrap();
    let blind = Place { serial: |_| None, ..c.place(true) };
    let (mut shelter, _) = Shelter::open(&blind, &c.root());
    let was = Some(Some(crate::save_shelter::print(&[1; 32])));
    assert_eq!(shelter.keep(&[Kept { was, ..kept(Kind::Sav, 5) }]), [true]);
    c.takes_again();
    // Whichever is listed first.
    c.restart();
    assert_eq!(c.on_card().0, Some(5));
    assert!(c.copies().0.contains(&0), "the other is nowhere");
}

/// The card changed names twice, and its first files are another's by now: they are not written
/// over by what is kept under the number alone.
#[test]
fn what_is_kept_by_number_does_not_go_over_a_file_of_another_name() {
    let mut c = console('a');
    kept_by_number(&mut c);
    let named = |c: &Console, digit: u8| {
        let _ = std::fs::remove_dir(c.root().join(CARD_ID));
        std::fs::write(c.root().join(CARD_ID), [digit; 32]).unwrap();
    };
    named(&c, b'c');
    c.restart();
    named(&c, b'e');
    let (mut shelter, _) = Shelter::open(&c.place(true), &c.root());
    assert_eq!(shelter.keep(&[kept(Kind::Sav, 5)]), [true]);
    Loss::Unreadable.hits(&c.root());
    let (mut shelter, _) = Shelter::open(&c.place(true), &c.root());
    assert_eq!(shelter.keep(&[kept(Kind::Sav, 7)]), [true]);
    let mut last: Vec<_> = files(&c)
        .iter()
        .map(|f| *std::fs::read(f).unwrap().last().unwrap())
        .collect();
    last.sort();
    assert_eq!(last, [0, 5, 6, 7]);
}

/// Another card, or a name put there meanwhile: none is written over.
#[test]
fn a_new_name_goes_to_the_card_it_was_drawn_for_only() {
    let c = console('a');
    Loss::Erased.hits(&c.root());
    let opened = || Shelter::open(&c.place(true), &c.root()).0;
    let mut shelter = opened();
    std::fs::write(c.root().join(CARD_ID), [b'e'; 32]).unwrap();
    assert!(shelter.name_the_card().is_none());
    assert_eq!(name(&c.root()), Some("e".repeat(32)));
    std::fs::remove_file(c.root().join(CARD_ID)).unwrap();
    let mut shelter = opened();
    c.swap(Id::Missing);
    number(&c.root(), 'b');
    assert!(shelter.name_the_card().is_none());
    assert_eq!(name(&c.root()), None, "the other card was named");
}

/// Known by its number, it gets a name while it still refuses its own: that name is enough from
/// there on.
#[test]
fn what_is_still_held_knows_the_new_name() {
    let mut c = console('a');
    kept_by_number(&mut c);
    c.restart();
    assert!(name(&c.root()).is_some() && !c.held.is_empty(), "setup");
    std::fs::remove_file(c.root().join("number")).unwrap();
    c.takes_again();
    c.all_landed(0, 6);
}

/// The held save had reached the card after all: it is the game's own, and needs no copy.
#[test]
fn a_held_save_found_on_the_card_is_not_copied() {
    let c = console('a');
    c.refuse();
    c.takes_again();
    std::fs::write(c.root().join("Saves/GBA/Emerald.sav"), [0; 32]).unwrap();
    assert!(c.save(6));
    assert_eq!(c.copies().0, Vec::<u8>::new());
}

/// A word about a save nobody knows is no word about a card without any.
#[test]
fn a_word_about_an_unknown_save_costs_no_state() {
    let mut c = Console::new();
    let word = Kept { ahead: vec![MGBA], bytes: Default::default(), ..kept(Kind::Unseen(MGBA), 0) };
    let (mut shelter, _) = Shelter::open(&c.place(true), &c.root());
    assert_eq!(shelter.keep(&[word]), [true]);
    Loss::Erased.hits(&c.root());
    std::fs::remove_file(c.root().join("Saves/GBA/Emerald.sav")).unwrap();
    c.restart();
    assert_eq!(c.on_card(), (None, Some(2)));
}

/// A card that can take no name is a new one at each start: the console is not written for that.
#[test]
fn a_card_without_a_name_does_not_wear_the_console() {
    let mut c = console('a');
    c.refuse();
    c.swap(Id::Missing);
    number(&c.root(), 'b');
    std::fs::remove_dir_all(c.root().join("Config")).unwrap();
    std::fs::write(c.root().join("Config"), b"").unwrap();
    let mut seen = Vec::new();
    for _ in 0..3 {
        c.restart();
        let mut all: Vec<_> = files(&c).iter().map(|f| std::fs::read(f).unwrap()).collect();
        all.sort();
        seen.push(all);
    }
    assert_eq!(c.copies(), (vec![0], vec![6]));
    assert!(seen[0] == seen[1] && seen[1] == seen[2], "written at each start");
}

/// The held save gives way as the card goes out: it is kept once, as what is to be copied.
#[test]
fn a_save_that_gave_way_is_not_kept_twice() {
    let c = console('a');
    let (mut shelter, _) = Shelter::open(&c.place(true), &c.root());
    let sav = kept(Kind::Sav, 7);
    assert_eq!(shelter.keep(std::slice::from_ref(&sav)), [true]);
    c.pull_out("first");
    assert_eq!(shelter.keep(&[Kept { kind: Kind::Aside, ..sav }]), [true]);
    assert_eq!(c.sheltered(), 1);
}
