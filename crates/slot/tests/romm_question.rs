//! The question between two saves, and a copy put back, beside the sending of saves to RomM:
//! the server gets the save in place once, and never what is only kept.

use std::cell::{Cell, RefCell};
use std::path::Path;

use slot::romm::links::{note, Link};
use slot::romm::save_api::{Listed, SaveApi, Version};
use slot::romm::save_place::Kind;
use slot::romm::save_send::{Pass, Sender};
use slot::romm::ApiError;
use slot::save_choice::settle::{settle, Pick};
use slot::save_choice::{store, Aside, Choice};
use slot::save_restore::list::{give_back, list};
use slot_store::Platform;
use tempfile::{tempdir, TempDir};

const HERE: &str = "here";
const SAV: &str = "Saves/GBA/Emerald.sav";
const COPY: &str = "Backups/sync/2026-12-24/Saves/GBA/Emerald.sav";

/// What it holds, the last the newest, and how many seconds from now that one is dated.
#[derive(Default)]
struct Server(RefCell<Vec<Vec<u8>>>, Cell<i64>);

impl SaveApi for Server {
    fn allowed(&self) -> Result<bool, ApiError> {
        Ok(true)
    }

    fn newest(&self, _: u64, _: Kind) -> Result<Listed, ApiError> {
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
        let got = self.0.borrow();
        let version = got.last().map(|sav| Version {
            id: got.len() as u64,
            size: sav.len() as u64,
            md5: slot_achievements::md5_hex(sav),
            at: now.saturating_add_signed(self.1.get()),
        });
        Ok(Listed { version, now: Some(now) })
    }

    fn content(&self, version: &Version) -> Result<Vec<u8>, ApiError> {
        Ok(self.0.borrow()[version.id as usize - 1].clone())
    }

    fn send(&self, _rom: u64, _: Kind, _name: &str, sav: &[u8]) -> Result<u64, ApiError> {
        let mut got = self.0.borrow_mut();
        got.push(sav.to_vec());
        Ok(got.len() as u64)
    }
}

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// Emerald, from the server, its save replaced by Salon's: the one of here waits for an answer.
fn asked() -> TempDir {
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
    put(d.path(), SAV, b"salon");
    put(d.path(), COPY, b"here");
    let choice = Choice {
        game: SAV.into(),
        from: "bbbb0002".into(),
        from_name: "Salon".into(),
        files: vec![Aside { path: SAV.into(), copy: COPY.into() }],
        ..Choice::default()
    };
    store::save(d.path(), &[choice]).unwrap();
    d
}

/// Two passes, the second after a restart: what the server has got since the start.
fn sent<'a>(d: &TempDir, server: &'a Server) -> std::cell::Ref<'a, Vec<Vec<u8>>> {
    for _ in 0..2 {
        let done = Sender::default().pass(d.path(), HERE, server, &|| false);
        assert_eq!(done, Pass::Done);
    }
    server.0.borrow()
}

fn put_first_back(d: &TempDir) {
    let cart = slot_store::scan(d.path()).unwrap().remove(0);
    let id = list(d.path(), &cart).copies[0].id.clone();
    give_back(d.path(), &cart, &id).unwrap();
}

#[test]
fn a_question_not_answered_sends_the_save_in_place_and_stays() {
    let (d, server) = (asked(), Server::default());
    assert_eq!(*sent(&d, &server), [b"salon"]);
    assert_eq!(store::load(d.path()).len(), 1);
    assert_eq!(std::fs::read(d.path().join(COPY)).unwrap(), b"here");
}

#[test]
fn the_save_of_here_chosen_is_sent_next() {
    let (d, server) = (asked(), Server::default());
    assert_eq!(sent(&d, &server).len(), 1);
    settle(d.path(), SAV, Pick::Mine).unwrap();
    assert_eq!(*sent(&d, &server), [&b"salon"[..], b"here"]);
}

#[test]
fn the_save_in_place_chosen_is_not_sent_again() {
    let (d, server) = (asked(), Server::default());
    assert_eq!(sent(&d, &server).len(), 1);
    settle(d.path(), SAV, Pick::InPlace).unwrap();
    assert_eq!(*sent(&d, &server), [b"salon"]);
}

#[test]
fn a_copy_put_back_is_sent_once_and_answers_the_question() {
    let (d, server) = (asked(), Server::default());
    assert_eq!(sent(&d, &server).len(), 1);
    put_first_back(&d);
    assert!(store::load(d.path()).is_empty());
    assert_eq!(*sent(&d, &server), [&b"salon"[..], b"here"]);
}

/// The server's save came in the place of the one here, which the player puts back: it goes to
/// the server, and what is there does not come again. Nor does one another console sent
/// meanwhile, but it is kept.
#[test]
fn a_save_the_server_replaced_stays_once_put_back() {
    for sent_meanwhile in [false, true] {
        let (d, server) = (asked(), Server::default());
        store::forget(d.path(), SAV).unwrap();
        std::fs::remove_dir_all(d.path().join("Backups")).unwrap();
        let sav = || std::fs::read(d.path().join(SAV)).unwrap();
        server.0.borrow_mut().push(b"theirs".to_vec());
        server.1.set(1_000);
        sent(&d, &server);
        assert_eq!(sav(), b"theirs");
        put_first_back(&d);
        assert_eq!(sav(), b"salon");
        let mut holds = vec![b"theirs".to_vec()];
        if sent_meanwhile {
            holds.push(b"later".to_vec());
            server.0.borrow_mut().push(b"later".to_vec());
            server.1.set(-1_000);
        }
        holds.push(b"salon".to_vec());
        assert_eq!(*sent(&d, &server), holds);
        assert_eq!(sav(), b"salon");
        let cart = slot_store::scan(d.path()).unwrap().remove(0);
        let copies = list(d.path(), &cart).copies.len();
        assert_eq!(copies, holds.len() - 1, "every save replaced can be put back");
    }
}
