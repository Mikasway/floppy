//! A game is put in while the card is not the one slot started with: it does not start, so
//! nothing played from that card is ever taken for the first one's.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use slot::app::Phase;
use slot::audio::StubSink;
use slot::persist::{self, Snapshot};
use slot::save_shelter::Place;
use slot::session::Session;
use slot_input::Action;
use slot_store::{Core, Platform};

const GBA: Platform = Platform::Gba;
const ID: &str = "Config/card-id.txt";

fn has_a_card(root: &Path) -> bool {
    root.join("Saves").is_dir()
}

fn start(root: &Path, own: &Path) -> Session {
    let place = Place { mounted: has_a_card, ..Place::sound(own.join("slot-saves")) };
    Session::boot_sheltered(root.to_owned(), Box::new(StubSink::new()), Some(place))
}

fn until(s: &mut Session, what: &str, done: impl Fn(&Session) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(s) {
        assert!(Instant::now() < end, "{what}: {:?}", s.app().phase());
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn settled(s: &Session) -> bool {
    matches!(s.app().phase(), Phase::Playing { .. } | Phase::Shelf)
}

fn playing(s: &Session) -> bool {
    matches!(s.app().phase(), Phase::Playing { .. })
}

/// The saves, the resume states and their copies.
fn games(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut dirs: Vec<_> = ["Saves", "States", "Backups"].map(|d| root.join(d)).into();
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten() {
            let path = e.unwrap().path();
            match path.is_dir() {
                true => dirs.push(path),
                false => {
                    out.insert(path.clone(), std::fs::read(path).unwrap());
                }
            }
        }
    }
    out
}

/// A card with a game, its save and its resume state.
fn fill(root: &Path, byte: u8) {
    persist::write_sav(root, GBA, "Emerald", &[byte; 8192]).unwrap();
    persist::write_resume(root, GBA, Core::Mgba, "Emerald", &[byte; 64]).unwrap();
}

#[test]
fn a_game_of_another_card_does_not_start_and_leaves_both_as_they_are() {
    // What the other card says of itself.
    let ids: [fn(&Path); 4] = [
        |id| std::fs::write(id, [b'b'; 32]).unwrap(),
        |_| {},
        |id| std::fs::write(id, b"b").unwrap(),
        |id| std::fs::create_dir_all(id).unwrap(),
    ];
    for (i, id) in ids.iter().enumerate() {
        let (d, other) = (tmp_root_with_carts(&["Emerald"]), tmp_root_with_carts(&["Emerald"]));
        let own = tempfile::tempdir().unwrap();
        for (root, byte) in [(d.path(), 1), (other.path(), 2)] {
            slot::root::ensure(root);
            common::clocked(root);
            fill(root, byte);
        }
        let _ = std::fs::remove_file(other.path().join(ID));
        id(&other.path().join(ID));
        let (root, first) = (d.path().join("in"), d.path().join("first"));
        // Moved around by its name, as a mount point is.
        std::fs::create_dir(&root).unwrap();
        let swap = |from: &Path, to: &Path| {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).unwrap() {
                let e = e.unwrap();
                if e.path() != root && e.path() != first {
                    std::fs::rename(e.path(), to.join(e.file_name())).unwrap();
                }
            }
        };
        swap(d.path(), &root);
        let before_a = games(&root);
        let mut s = start(&root, own.path());
        swap(&root, &first);
        swap(other.path(), &root);
        let before_b = games(&root);
        s.app_mut().apply(Action::Insert);
        // Out again without having been played.
        let end = Instant::now() + Duration::from_secs(20);
        let mut moved = false;
        while !(moved && settled(&s)) {
            assert!(Instant::now() < end, "id {i}: {:?}", s.app().phase());
            s.update(1.0 / 60.0);
            moved |= !settled(&s);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!playing(&s), "id {i}: the other card's game started");
        s.app_mut().tick_ms(1_000_000);
        assert!(s.app().card_alarm(), "id {i}: nothing is said");
        let cause = if i == 0 { "wrong card" } else { "card error" };
        assert_eq!(s.app().failing_save(), Some(("Emerald.sav".into(), cause)), "id {i}");
        assert!(s.app().held_saves().is_empty(), "id {i}");
        s.app_mut().settle_saves();
        assert!(games(&root) == before_b, "id {i}: the other card was written");
        // Slot starts again with it: its game is its own, and nothing came from the first.
        drop(s);
        let s = start(&root, own.path());
        assert!(s.app().held_saves().missing().is_none(), "id {i}");
        assert!(games(&root) == before_b, "id {i}: something came from the first card");
        drop(s);
        // And with the first one.
        let b = tempfile::tempdir().unwrap();
        swap(&root, b.path());
        swap(&first, &root);
        let mut s = start(&root, own.path());
        assert!(s.app().held_saves().missing().is_none(), "id {i}");
        assert!(games(&root) == before_a, "id {i}: something came from the other card");
        s.app_mut().apply(Action::Insert);
        until(&mut s, "never played", playing);
        assert_eq!(s.emu().unwrap().snapshot().save_ram(), Some(vec![1; 8192]), "id {i}");
    }
}

/// The first card back, slot still running: its games start again, and the alarm goes.
#[test]
fn the_games_start_again_with_the_first_card_back() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let own = tempfile::tempdir().unwrap();
    slot::root::ensure(d.path());
    common::clocked(d.path());
    fill(d.path(), 1);
    let mut s = start(d.path(), own.path());
    let id = std::fs::read(d.path().join(ID)).unwrap();
    std::fs::write(d.path().join(ID), [b'b'; 32]).unwrap();
    s.app_mut().apply(Action::Insert);
    until(&mut s, "never went in", |s| !settled(s));
    until(&mut s, "never settled", settled);
    assert!(!playing(&s));
    std::fs::write(d.path().join(ID), id).unwrap();
    s.app_mut().apply(Action::Insert);
    until(&mut s, "never went in", |s| !settled(s));
    until(&mut s, "never settled", settled);
    assert!(playing(&s), "still refused");
    assert_eq!(s.app().held_saves().failing(), None);
}

/// The game started from the card's resume state, then the card lost its identity: a newer
/// state that reached the card is not written over by the one slot kept.
#[test]
fn a_kept_state_gives_way_to_one_newer_than_the_game_started_from() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let own = tempfile::tempdir().unwrap();
    slot::root::ensure(d.path());
    common::clocked(d.path());
    fill(d.path(), 1);
    // As long as the core here has them.
    let state = |byte| persist::write_resume(d.path(), GBA, Core::Mgba, "Emerald", &[byte; 8]);
    state(1).unwrap();
    let mut s = start(d.path(), own.path());
    s.app_mut().apply(Action::Insert);
    until(&mut s, "never played", playing);
    std::fs::remove_file(d.path().join(ID)).unwrap();
    s.app_mut().flush_resume();
    assert!(!s.app().held_saves().is_empty(), "setup: the card took it");
    drop(s);
    state(9).unwrap();
    drop(start(d.path(), own.path()));
    let there = persist::read_resume(d.path(), GBA, Core::Mgba, "Emerald").unwrap();
    assert_eq!(there, Some(vec![9; 8]), "gone back in time");
}
