use std::cell::{Cell, RefCell};
use std::path::Path;

use slot::romm::links::{follow, note, Link};
use slot::romm::save_api::{Listed, SaveApi, Version};
use slot::romm::save_place::Kind;
use slot::romm::save_book::SAVES;
use slot::romm::save_send::{Pass, Sender};
use slot::romm::ApiError;
use slot_store::Platform;
use tempfile::{tempdir, TempDir};

const HERE: &str = "here";

#[derive(Default)]
struct Server {
    got: RefCell<Vec<(u64, String, Vec<u8>)>>,
    fails: RefCell<Option<ApiError>>,
}

impl SaveApi for Server {
    fn allowed(&self) -> Result<bool, ApiError> {
        Ok(true)
    }

    fn newest(&self, _: u64, _: Kind) -> Result<Listed, ApiError> {
        Ok(Listed::default())
    }

    fn content(&self, _: &Version) -> Result<Vec<u8>, ApiError> {
        Err(ApiError::NotFound)
    }

    fn send(&self, rom_id: u64, _: Kind, name: &str, sav: &[u8]) -> Result<u64, ApiError> {
        let mut got = self.got.borrow_mut();
        got.push((rom_id, name.into(), sav.to_vec()));
        match &*self.fails.borrow() {
            Some(e) => Err(e.clone()),
            None => Ok(got.len() as u64),
        }
    }
}

impl Server {
    fn count(&self) -> usize {
        self.got.borrow().len()
    }

    fn fail(&self, e: Option<ApiError>) {
        *self.fails.borrow_mut() = e;
    }
}

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn linked(root: &Path, rom_id: u64, platform: Platform, file: &str) {
    put(
        root,
        &format!("Games/{}/{file}", platform.dir_name()),
        b"rom",
    );
    let link = Link {
        rom_id,
        size: 3,
        server: HERE.into(),
        platform,
        stem: file.rsplit_once('.').unwrap().0.into(),
    };
    note(root, link).unwrap();
}

fn card() -> TempDir {
    let d = tempdir().unwrap();
    linked(d.path(), 7, Platform::Gba, "Emerald.gba");
    put(d.path(), "Saves/GBA/Emerald.sav", b"first");
    d
}

fn pass(sender: &mut Sender, d: &TempDir, server: &Server) -> Pass {
    sender.pass(d.path(), HERE, server, &|| false)
}

#[test]
fn a_save_is_sent_once_then_again_when_it_changes() {
    let (d, server, mut s) = (card(), Server::default(), Sender::default());
    assert_eq!(pass(&mut s, &d, &server), Pass::Done);
    assert_eq!(pass(&mut s, &d, &server), Pass::Done);
    let first = (7, "Emerald.sav".to_string(), b"first".to_vec());
    assert_eq!(*server.got.borrow(), [first]);
    // After a restart too.
    pass(&mut Sender::default(), &d, &server);
    assert_eq!(server.count(), 1);
    put(d.path(), "Saves/GBA/Emerald.sav", b"second");
    pass(&mut s, &d, &server);
    assert_eq!(server.got.borrow()[1].2, b"second");
}

#[test]
fn nothing_of_a_save_changes_on_the_card() {
    let (d, server) = (card(), Server::default());
    pass(&mut Sender::default(), &d, &server);
    let sav = std::fs::read(d.path().join("Saves/GBA/Emerald.sav")).unwrap();
    assert_eq!(sav, b"first");
    assert!(!d.path().join("Backups").exists());
}

#[test]
fn a_renamed_game_goes_on_with_its_save() {
    let (d, server, mut s) = (card(), Server::default(), Sender::default());
    pass(&mut s, &d, &server);
    follow(d.path(), Platform::Gba, "Emerald", Some("Mine"));
    for (dir, ext) in [("Games/GBA", "gba"), ("Saves/GBA", "sav")] {
        let dir = d.path().join(dir);
        let (from, to) = (format!("Emerald.{ext}"), format!("Mine.{ext}"));
        std::fs::rename(dir.join(from), dir.join(to)).unwrap();
    }
    pass(&mut s, &d, &server);
    assert_eq!(server.count(), 1);
    put(d.path(), "Saves/GBA/Mine.sav", b"later");
    pass(&mut s, &d, &server);
    assert_eq!(server.got.borrow()[1].1, "Mine.sav");
}

#[test]
fn another_game_or_another_server_gets_nothing() {
    let (d, server) = (card(), Server::default());
    let elsewhere = Sender::default().pass(d.path(), "elsewhere", &server, &|| false);
    assert_eq!(elsewhere, Pass::Done);
    put(d.path(), "Games/GBA/Emerald.gba", b"another game");
    pass(&mut Sender::default(), &d, &server);
    std::fs::remove_file(d.path().join("Games/GBA/Emerald.gba")).unwrap();
    pass(&mut Sender::default(), &d, &server);
    assert_eq!(server.count(), 0);
}

#[test]
fn a_save_that_holds_nothing_or_does_not_read_is_not_sent() {
    let (d, server) = (card(), Server::default());
    let path = d.path().join("Saves/GBA/Emerald.sav");
    for nothing in [vec![], vec![0; 1024], vec![0xff; 1024]] {
        std::fs::write(&path, nothing).unwrap();
        pass(&mut Sender::default(), &d, &server);
    }
    let big = std::fs::File::create(&path).unwrap();
    big.set_len((64 << 20) + 1).unwrap();
    drop(big);
    pass(&mut Sender::default(), &d, &server);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    pass(&mut Sender::default(), &d, &server);
    assert_eq!(server.count(), 0);
}

#[test]
fn a_port_whose_saves_are_its_own_waits() {
    let (d, server) = (tempdir().unwrap(), Server::default());
    linked(d.path(), 1, Platform::Port, "Slug.port");
    let kept = slot::persist::sav_name(Platform::Port, "Slug");
    put(d.path(), &kept, b"part of it");
    linked(d.path(), 2, Platform::Ps1, "Disc.chd");
    put(d.path(), "Saves/PS1/Disc.sav", b"card one");
    pass(&mut Sender::default(), &d, &server);
    let sent: Vec<u64> = server.got.borrow().iter().map(|g| g.0).collect();
    assert_eq!(sent, [2]);
}

#[test]
fn a_cut_link_notes_nothing_and_the_next_pass_sends() {
    let (d, server, mut s) = (card(), Server::default(), Sender::default());
    for e in [ApiError::Offline, ApiError::Dropped, ApiError::Server(503)] {
        server.fail(Some(e));
        assert_eq!(pass(&mut s, &d, &server), Pass::Cut);
        assert!(!d.path().join(SAVES).exists());
    }
    server.fail(None);
    assert_eq!(pass(&mut s, &d, &server), Pass::Done);
    assert_eq!(server.count(), 4);
}

#[test]
fn a_refused_save_waits_for_a_change_and_holds_no_other_back() {
    let (d, server, mut s) = (card(), Server::default(), Sender::default());
    linked(d.path(), 8, Platform::Gb, "Zelda.gb");
    put(d.path(), "Saves/GB/Zelda.sav", b"zelda");
    server.fail(Some(ApiError::Client(413)));
    assert_eq!(pass(&mut s, &d, &server), Pass::Done);
    assert_eq!(server.count(), 2);
    pass(&mut s, &d, &server);
    assert_eq!(server.count(), 2);
    server.fail(None);
    put(d.path(), "Saves/GB/Zelda.sav", b"zelda, later");
    pass(&mut s, &d, &server);
    assert_eq!(server.got.borrow()[2].0, 8);
    assert_eq!(server.count(), 3);
}

#[test]
fn a_pairing_without_the_right_stops_at_once() {
    let (d, server) = (card(), Server::default());
    linked(d.path(), 8, Platform::Gb, "Zelda.gb");
    put(d.path(), "Saves/GB/Zelda.sav", b"zelda");
    server.fail(Some(ApiError::Client(403)));
    assert_eq!(pass(&mut Sender::default(), &d, &server), Pass::NotAllowed);
    assert_eq!(server.count(), 1);
}

#[test]
fn a_game_put_in_stops_the_pass_between_two_saves() {
    let (d, server) = (card(), Server::default());
    linked(d.path(), 8, Platform::Gb, "Zelda.gb");
    put(d.path(), "Saves/GB/Zelda.sav", b"zelda");
    let looked = Cell::new(0);
    let halted = || looked.replace(looked.get() + 1) == 1;
    let out = Sender::default().pass(d.path(), HERE, &server, &halted);
    assert_eq!((out, server.count()), (Pass::Cut, 1));
}
