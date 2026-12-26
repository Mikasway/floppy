//! Consoles that share a game's save through the server.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;

use slot::romm::links::{note, Link};
use slot::romm::save_api::{Listed, SaveApi, Version};
use slot::romm::save_place::Kind;
use slot::romm::save_send::{Pass, Sender};
use slot::romm::ApiError;
use slot_store::Platform;
use tempfile::{tempdir, TempDir};

const HERE: &str = "here";
const SAV: &str = "Saves/GBA/Emerald.sav";
/// 2026-01-01.
const JAN: u64 = 1_767_225_600;

/// Keeps every version; the one sent again becomes the newest, as RomM does.
#[derive(Default)]
struct Server {
    all: RefCell<Vec<(Version, Vec<u8>)>>,
    clock: Cell<u64>,
    fetched: Cell<usize>,
    sends: Cell<usize>,
    fails: RefCell<Option<ApiError>>,
    no_content: RefCell<Option<ApiError>>,
    no_send: RefCell<Option<ApiError>>,
    /// Run while the content is on its way.
    meanwhile: RefCell<Option<Box<dyn FnOnce() + Send>>>,
}

impl SaveApi for Server {
    fn allowed(&self) -> Result<bool, ApiError> {
        Ok(true)
    }

    fn newest(&self, _: u64, _: Kind) -> Result<Listed, ApiError> {
        if let Some(e) = &*self.fails.borrow() {
            return Err(e.clone());
        }
        let all = self.all.borrow();
        let version = all.iter().map(|(v, _)| v).max_by_key(|v| (v.at, v.id));
        Ok(Listed {
            version: version.cloned(),
            now: Some(JAN + self.clock.get()),
        })
    }

    fn content(&self, version: &Version) -> Result<Vec<u8>, ApiError> {
        self.fetched.set(self.fetched.get() + 1);
        if let Some(event) = self.meanwhile.take() {
            event();
        }
        if let Some(e) = &*self.no_content.borrow() {
            return Err(e.clone());
        }
        let all = self.all.borrow();
        Ok(all
            .iter()
            .find(|(v, _)| v.id == version.id)
            .unwrap()
            .1
            .clone())
    }

    fn send(&self, _: u64, _: Kind, _: &str, sav: &[u8]) -> Result<u64, ApiError> {
        self.sends.set(self.sends.get() + 1);
        if let Some(e) = &*self.no_send.borrow() {
            return Err(e.clone());
        }
        Ok(self.add(sav))
    }
}

impl Server {
    fn add(&self, sav: &[u8]) -> u64 {
        self.clock.set(self.clock.get() + 100);
        let at = JAN + self.clock.get();
        let mut all = self.all.borrow_mut();
        if let Some((v, _)) = all.iter_mut().find(|(_, s)| s == sav) {
            v.at = at;
            return v.id;
        }
        let id = all.len() as u64 + 1;
        let (size, md5) = (sav.len() as u64, slot_achievements::md5_hex(sav));
        all.push((Version { id, size, md5, at }, sav.to_vec()));
        id
    }

    fn holds(&self) -> Vec<Vec<u8>> {
        self.all.borrow().iter().map(|(_, s)| s.clone()).collect()
    }
}

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A console with the game, that saved `at` seconds into the year.
struct Console(TempDir, Sender);

impl Console {
    fn new() -> Console {
        let d = tempdir().unwrap();
        put(d.path(), "Games/GBA/Emerald.gba", b"rom");
        let link = Link {
            rom_id: 7,
            size: 3,
            server: HERE.into(),
            platform: Platform::Gba,
            stem: "Emerald".into(),
        };
        note(d.path(), link).unwrap();
        Console(d, Sender::default())
    }

    fn plays(&self, sav: &[u8], at: u64) {
        put(self.0.path(), SAV, sav);
        let file = std::fs::File::options()
            .write(true)
            .open(self.0.path().join(SAV));
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(JAN + at);
        file.unwrap().set_modified(at).unwrap();
    }

    /// How the pass ended, and how many saves came.
    fn pass(&mut self, server: &Server) -> (Pass, usize) {
        let pass = self.1.pass(self.0.path(), HERE, server, &|| false);
        (pass, self.1.took())
    }

    fn sav(&self) -> Option<Vec<u8>> {
        std::fs::read(self.0.path().join(SAV)).ok()
    }

    fn copies(&self) -> Vec<Vec<u8>> {
        let days = std::fs::read_dir(self.0.path().join("Backups/sync"));
        let days = days.into_iter().flatten().flatten();
        days.flat_map(|day| std::fs::read_dir(day.path().join("Saves/GBA")).unwrap())
            .map(|copy| std::fs::read(copy.unwrap().path()).unwrap())
            .collect()
    }
}

#[test]
fn a_save_goes_round_two_consoles() {
    let (server, mut a, mut b) = (Server::default(), Console::new(), Console::new());
    a.plays(b"one", 10);
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(b.pass(&server), (Pass::Done, 1));
    assert_eq!(b.sav().unwrap(), b"one");
    // Received, it is not sent back.
    assert_eq!(b.pass(&server), (Pass::Done, 0));
    assert_eq!(server.sends.get(), 1);
    b.plays(b"two", 20);
    b.pass(&server);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(
        (a.sav().unwrap(), a.copies()),
        (b"two".to_vec(), vec![b"one".to_vec()])
    );
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!((server.sends.get(), server.fetched.get()), (2, 2));
}

#[test]
fn two_saves_played_apart_are_both_found_again() {
    // Played here before the other was sent, then after.
    for (at, wins) in [(50, &b"theirs"[..]), (5_000, b"mine")] {
        let (server, mut a) = (Server::default(), Console::new());
        server.add(b"theirs");
        a.plays(b"mine", at);
        let took = usize::from(wins == b"theirs");
        assert_eq!(a.pass(&server), (Pass::Done, took));
        assert_eq!(a.sav().unwrap(), wins);
        let lost = if took == 1 { &b"mine"[..] } else { b"theirs" };
        assert_eq!(a.copies(), [lost]);
        assert_eq!(server.sends.get(), 1 - took);
        // Settled: nothing more moves.
        assert_eq!(a.pass(&server), (Pass::Done, 0));
        assert_eq!((server.sends.get(), server.fetched.get()), (1 - took, 1));
    }
}

#[test]
fn the_save_that_lost_is_copied_before_the_other_goes() {
    let (server, mut a) = (Server::default(), Console::new());
    server.add(b"theirs");
    a.plays(b"mine", 5_000);
    put(a.0.path(), "Backups/sync", b"in the way");
    a.pass(&server);
    assert_eq!(server.sends.get(), 0);
    assert_eq!(a.sav().unwrap(), b"mine");
}

#[test]
fn the_same_on_both_is_only_noted() {
    let (server, mut a) = (Server::default(), Console::new());
    server.add(b"same");
    a.plays(b"same", 10);
    a.pass(&server);
    assert_eq!((server.sends.get(), server.fetched.get()), (0, 0));
    // Known from there on: a newer one is not a conflict.
    server.add(b"next");
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.sav().unwrap(), b"next");
}

#[test]
fn a_blank_save_there_is_not_taken_nor_asked_for_again() {
    let (server, mut a) = (Server::default(), Console::new());
    server.add(&[0xff; 1024]);
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    a.pass(&server);
    assert_eq!((a.sav(), server.fetched.get()), (None, 1));
    a.plays(b"mine", 10);
    a.pass(&server);
    assert_eq!(server.holds().last().unwrap(), b"mine");
    assert_eq!(a.sav().unwrap(), b"mine");
}

#[test]
fn a_save_that_came_wrong_changes_nothing_and_is_asked_again() {
    let (server, mut a) = (Server::default(), Console::new());
    server.add(b"theirs");
    a.plays(b"mine", 10);
    *server.no_content.borrow_mut() = Some(ApiError::Truncated);
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!((a.sav().unwrap(), a.copies().len()), (b"mine".to_vec(), 0));
    assert_eq!(server.sends.get(), 0);
    *server.no_content.borrow_mut() = None;
    assert_eq!(a.pass(&server), (Pass::Done, 1));
}

#[test]
fn a_game_put_in_while_it_comes_keeps_its_save() {
    let (server, mut a) = (Server::default(), Console::new());
    server.add(b"theirs");
    a.plays(b"mine", 10);
    let game = Arc::new(AtomicBool::new(false));
    let put_in = game.clone();
    *server.meanwhile.borrow_mut() = Some(Box::new(move || put_in.store(true, SeqCst)));
    let pass = a.1.pass(a.0.path(), HERE, &server, &|| game.load(SeqCst));
    assert_eq!((pass, a.1.took()), (Pass::Cut, 0));
    assert_eq!((a.sav().unwrap(), a.copies().len()), (b"mine".to_vec(), 0));
    game.store(false, SeqCst);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
}

/// A game played while its older save wins nothing must not be sent under its feet either.
#[test]
fn a_game_put_in_while_it_comes_sends_nothing() {
    let (server, mut a) = (Server::default(), Console::new());
    server.add(b"theirs");
    a.plays(b"mine", 5_000);
    let game = Arc::new(AtomicBool::new(false));
    let put_in = game.clone();
    *server.meanwhile.borrow_mut() = Some(Box::new(move || put_in.store(true, SeqCst)));
    let pass = a.1.pass(a.0.path(), HERE, &server, &|| game.load(SeqCst));
    assert_eq!((pass, server.sends.get()), (Pass::Cut, 0));
}

#[test]
fn a_save_played_while_the_other_comes_stays_and_is_looked_at_again() {
    let (server, mut a) = (Server::default(), Console::new());
    server.add(b"theirs");
    a.plays(b"mine", 10);
    let path = a.0.path().join(SAV);
    *server.meanwhile.borrow_mut() =
        Some(Box::new(move || std::fs::write(path, b"since").unwrap()));
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!((a.sav().unwrap(), a.copies().len()), (b"since".to_vec(), 0));
    a.plays(b"since", 20);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(
        (a.sav().unwrap(), a.copies()),
        (b"theirs".to_vec(), vec![b"since".to_vec()])
    );
}

#[test]
fn a_console_with_a_false_date_loses_and_keeps_its_copy() {
    let (server, mut a) = (Server::default(), Console::new());
    server.add(b"theirs");
    put(a.0.path(), SAV, b"mine");
    let file = std::fs::File::options()
        .write(true)
        .open(a.0.path().join(SAV))
        .unwrap();
    let y2k = std::time::UNIX_EPOCH + std::time::Duration::from_secs(946_684_800);
    file.set_modified(y2k).unwrap();
    drop(file);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.copies(), [b"mine"]);
    // Set far ahead: the server's clock tells.
    let (server, mut a) = (Server::default(), Console::new());
    server.add(b"theirs");
    a.plays(b"mine", 40 * 86_400);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.copies(), [b"mine"]);
}

#[test]
fn a_save_here_that_does_not_read_is_left_alone() {
    let (server, mut a) = (Server::default(), Console::new());
    server.add(b"theirs");
    std::fs::create_dir_all(a.0.path().join(SAV)).unwrap();
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(server.fetched.get(), 0);
    assert!(a.0.path().join(SAV).is_dir());
}

#[test]
fn a_list_that_fails_stops_or_skips() {
    let (server, mut a) = (Server::default(), Console::new());
    a.plays(b"mine", 10);
    for (e, want) in [
        (ApiError::Offline, Pass::Cut),
        (ApiError::Server(503), Pass::Cut),
        (ApiError::Client(403), Pass::NotAllowed),
        (ApiError::NotFound, Pass::Done),
        (ApiError::Client(422), Pass::Done),
    ] {
        *server.fails.borrow_mut() = Some(e);
        assert_eq!(a.pass(&server), (want, 0));
        // What the server has is not known: nothing goes over it.
        assert_eq!(server.sends.get(), 0);
    }
}

/// The version agreed on goes away from the server, or the page replaces what is in it.
#[test]
fn a_version_changed_there_comes_and_one_gone_changes_nothing() {
    let (server, mut a) = (Server::default(), Console::new());
    a.plays(b"one", 10);
    a.pass(&server);
    let gone = server.all.take();
    a.pass(&server);
    assert_eq!((server.sends.get(), a.sav().unwrap()), (1, b"one".to_vec()));
    let (mut v, _) = gone[0].clone();
    v.md5 = slot_achievements::md5_hex(b"edited");
    server.all.borrow_mut().push((v, b"edited".to_vec()));
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(
        (a.sav().unwrap(), a.copies()),
        (b"edited".to_vec(), vec![b"one".to_vec()])
    );
}
