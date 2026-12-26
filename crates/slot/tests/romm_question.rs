//! The question between two saves, and a copy put back, beside the sending of saves to RomM:
//! the server gets the save in place once, and never what is only kept.

use std::cell::RefCell;
use std::path::Path;

use slot::romm::links::{note, Link};
use slot::romm::save_api::SaveApi;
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

#[derive(Default)]
struct Server(RefCell<Vec<Vec<u8>>>);

impl SaveApi for Server {
    fn allowed(&self) -> Result<bool, ApiError> {
        Ok(true)
    }

    fn send(&self, _rom: u64, _name: &str, sav: &[u8]) -> Result<u64, ApiError> {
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
    let cart = slot_store::scan(d.path()).unwrap().remove(0);
    let id = list(d.path(), &cart).copies[0].id.clone();
    give_back(d.path(), &cart, &id).unwrap();
    assert!(store::load(d.path()).is_empty());
    assert_eq!(*sent(&d, &server), [&b"salon"[..], b"here"]);
}
