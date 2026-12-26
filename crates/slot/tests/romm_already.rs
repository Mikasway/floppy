//! Games asked for from the server that are on the card already.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use slot::romm::api::{Api, ApiError, Cancel, Install, Outcome, Pending, Poll, RomInfo, Room};
use slot::romm::jobs::Runner;
use slot::romm::links::{self, server_key, Link};
use slot::romm::save_api::{Listed, SaveApi, Version};
use slot::romm::save_place::Kind;
use slot::romm::save_book::{Agreed, Book};
use slot::romm::{RomFile, RommConf};
use slot_store::Platform;
use tempfile::{tempdir, TempDir};

/// 2026-01-01.
const JAN: u64 = 1_767_225_600;

#[derive(Default)]
struct State {
    roms: BTreeMap<u64, RomInfo>,
    asked: Option<Install>,
    /// How many were asked for: each has its own id.
    count: usize,
    fetched: usize,
    told: Vec<Outcome>,
    /// The save the server has of each game, sent 100 s into the year.
    saves: BTreeMap<u64, Vec<u8>>,
    sent: Vec<(u64, Vec<u8>)>,
}

#[derive(Clone, Default)]
struct Server(Arc<Mutex<State>>);

impl SaveApi for Server {
    fn allowed(&self) -> Result<bool, ApiError> {
        Ok(true)
    }
    fn newest(&self, rom_id: u64, _: Kind) -> Result<Listed, ApiError> {
        let s = self.0.lock().unwrap();
        let version = s.saves.get(&rom_id).map(|sav| Version {
            id: rom_id,
            size: sav.len() as u64,
            md5: slot_achievements::md5_hex(sav),
            at: JAN + 100,
        });
        let now = Some(JAN + 1_000);
        Ok(Listed { version, now })
    }
    fn content(&self, version: &Version) -> Result<Vec<u8>, ApiError> {
        Ok(self.0.lock().unwrap().saves[&version.id].clone())
    }
    fn send(&self, rom_id: u64, _: Kind, _: &str, sav: &[u8]) -> Result<u64, ApiError> {
        self.0.lock().unwrap().sent.push((rom_id, sav.to_vec()));
        Ok(900)
    }
}

impl Api for Server {
    fn version(&self) -> Result<String, ApiError> {
        Ok("5.5.2".into())
    }
    fn pair_start(&self, _: &RommConf) -> Result<Pending, ApiError> {
        Err(ApiError::Offline)
    }
    fn pair_poll(&self, _: &str) -> Result<Poll, ApiError> {
        Err(ApiError::Offline)
    }
    fn enable_install(&self, _: &str, _: &str) -> Result<(), ApiError> {
        Ok(())
    }
    fn claim(&self) -> Result<Vec<Install>, ApiError> {
        Ok(self.0.lock().unwrap().asked.take().into_iter().collect())
    }
    fn device_exists(&self) -> Result<bool, ApiError> {
        Ok(true)
    }
    fn rom(&self, id: u64) -> Result<RomInfo, ApiError> {
        Ok(self.0.lock().unwrap().roms[&id].clone())
    }
    fn download(
        &self,
        _: u64,
        _: &str,
        _: &[u64],
        to: &Path,
        _: &Room,
        _: &Cancel,
    ) -> Result<(), ApiError> {
        self.0.lock().unwrap().fetched += 1;
        std::fs::write(to, zip_of("Game.gba", b"rom")).unwrap();
        Ok(())
    }
    fn report(&self, _: &str, outcome: &Outcome) -> Result<(), ApiError> {
        self.0.lock().unwrap().told.push(outcome.clone());
        Ok(())
    }
    fn delete_device(&self) -> Result<(), ApiError> {
        Ok(())
    }
}

fn zip_of(name: &str, bytes: &[u8]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut out);
    zip.start_file(name, zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut zip, bytes).unwrap();
    zip.finish().unwrap();
    out.into_inner()
}

fn conf() -> RommConf {
    RommConf {
        server: "romm.local".into(),
        device_id: Some("d1".into()),
        token: Some("t1".into()),
        ..RommConf::default()
    }
}

/// A console paired with a server.
struct Console {
    d: TempDir,
    server: Server,
    runner: Runner,
}

impl Console {
    fn new() -> Console {
        let (d, server) = (tempdir().unwrap(), Server::default());
        slot::root::ensure(d.path());
        let (a, b) = (server.clone(), server.clone());
        let runner = Runner::new(
            d.path().into(),
            Box::new(move |_| Box::new(a.clone())),
            |_, _| false,
        );
        let mut runner = runner.with_saves(Box::new(move |_| Box::new(b.clone())));
        runner.start(&conf());
        Console { d, server, runner }
    }

    fn put(&self, path: &str, bytes: &[u8]) {
        let path = self.d.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// The server has `name`, of `size` bytes, as its game `rom_id`.
    fn there(&self, rom_id: u64, slug: &str, name: &str, size: Option<u64>) {
        let rom = RomInfo {
            platform_slug: slug.into(),
            fs_name: name.into(),
            size,
            files: Vec::new(),
        };
        self.server.0.lock().unwrap().roms.insert(rom_id, rom);
    }

    /// Asks for the game, that is there already: what is linked then.
    fn ask(&mut self, rom_id: u64) -> Vec<Link> {
        let mut s = self.server.0.lock().unwrap();
        s.count += 1;
        s.asked = Some(Install {
            id: format!("r{}", s.count),
            rom_id,
            file_ids: vec![1],
        });
        drop(s);
        let task = self.runner.claim(&mut |_| {}).expect("an install");
        let id = task.id().to_string();
        let result = task.run(&mut |_| {});
        self.runner.ran(&id, result, &mut |_| {});
        let told = self.server.0.lock().unwrap().told.pop();
        assert_eq!(told, Some(Outcome::AlreadyInstalled));
        self.links()
    }

    fn links(&self) -> Vec<Link> {
        links::load(self.d.path()).unwrap()
    }

    /// The save `path`, written `at` seconds into the year.
    fn plays(&self, path: &str, sav: &[u8], at: u64) {
        self.put(path, sav);
        let file = std::fs::File::options()
            .write(true)
            .open(self.d.path().join(path));
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(JAN + at);
        file.unwrap().set_modified(at).unwrap();
    }

    fn pass(&mut self) -> Vec<(u64, Vec<u8>)> {
        self.runner.send_saves(&mut |_| {});
        std::mem::take(&mut self.server.0.lock().unwrap().sent)
    }

    fn read(&self, path: &str) -> Vec<u8> {
        std::fs::read(self.d.path().join(path)).unwrap()
    }

    fn copies(&self) -> Vec<Vec<u8>> {
        let days = std::fs::read_dir(self.d.path().join("Backups/sync"));
        let days = days.into_iter().flatten().flatten();
        days.flat_map(|day| std::fs::read_dir(day.path().join("Saves/GBA")).unwrap())
            .map(|copy| std::fs::read(copy.unwrap().path()).unwrap())
            .collect()
    }
}

fn link(rom_id: u64, platform: Platform, stem: &str) -> Link {
    Link {
        rom_id,
        size: 3,
        server: server_key(&conf().origin()),
        platform,
        stem: stem.into(),
    }
}

const SAV: &str = "Saves/GBA/Game.sav";

#[test]
fn a_game_of_the_same_name_and_size_is_the_servers() {
    let mut c = Console::new();
    c.put("Games/GBA/Game.gba", b"rom");
    c.put("Games/GBA/Game.txt", b"notes");
    c.there(7, "gba", "Game.gba", Some(3));
    assert_eq!(c.ask(7), [link(7, Platform::Gba, "Game")]);
    c.plays(SAV, b"mine", 10);
    assert_eq!(c.pass(), [(7, b"mine".to_vec())]);
    assert_eq!(c.server.0.lock().unwrap().fetched, 0);
    assert_eq!(c.read("Games/GBA/Game.gba"), b"rom");
}

/// The size is that of the file asked for, not of the folder it is in.
#[test]
fn a_game_in_a_folder_of_the_server_goes_by_its_own_size() {
    for (size, linked) in [(3, 1), (30, 0)] {
        let mut c = Console::new();
        c.put("Games/GBA/Game.gba", b"rom");
        c.there(7, "gba", "Folder", Some(33 - size));
        let file = |id, name: &str, size| RomFile {
            id,
            file_name: name.into(),
            size: Some(size),
        };
        let files = vec![file(2, "Notes.txt", 33 - size), file(1, "Game.gba", size)];
        let mut s = c.server.0.lock().unwrap();
        s.roms.get_mut(&7).unwrap().files = files;
        drop(s);
        assert_eq!(c.ask(7).len(), linked, "{size}");
    }
}

#[test]
fn a_game_of_another_size_or_another_name_is_not() {
    for (platform, slug, here, there, size) in [
        ("GBA", "gba", "Game.gba", "Game.gba", Some(4)),
        ("GBA", "gba", "Game.gba", "Game.gba", Some(2)),
        ("GBA", "gba", "Game.gba", "Game.gba", None),
        ("SNES", "snes", "Game.smc", "Game.sfc", Some(3)),
        ("SNES", "snes", "Game.zip", "Game.sfc", Some(3)),
    ] {
        let mut c = Console::new();
        c.put(&format!("Games/{platform}/{here}"), b"rom");
        c.there(7, slug, there, size);
        assert_eq!(c.ask(7), [], "{here} {there} {size:?}");
        c.put(&format!("Saves/{platform}/Game.sav"), b"mine");
        assert_eq!(c.pass(), [], "{here} {there} {size:?}");
    }
}

#[test]
fn a_folder_called_as_the_game_is_not_the_game() {
    let mut c = Console::new();
    let folder = c.d.path().join("Games/GBA/Game.gba");
    std::fs::create_dir(&folder).unwrap();
    let size = std::fs::metadata(&folder).unwrap().len();
    c.there(7, "gba", "Game.gba", Some(size));
    assert_eq!(c.ask(7), []);
}

/// What the zip weighs says nothing of the game in it.
#[test]
fn a_game_zipped_on_the_server_is_not_linked() {
    let mut c = Console::new();
    c.put("Games/GBA/Game.gba", b"rom");
    c.there(7, "gba", "Game.zip", Some(3));
    assert_eq!(c.ask(7), []);
}

/// They share one save on the card, that is not known to be the server's game's.
#[test]
fn two_games_that_share_their_saves_are_not_linked() {
    let mut c = Console::new();
    c.put("Games/SNES/Game.sfc", b"rom");
    c.put("Games/SNES/Game.smc", b"rom");
    c.there(7, "snes", "Game.sfc", Some(3));
    assert_eq!(c.ask(7), []);
}

#[test]
fn a_game_in_other_letters_is_linked_under_its_name_here() {
    let mut c = Console::new();
    c.put("Games/GBA/GAME.GBA", b"rom");
    c.there(7, "gba", "Game.gba", Some(3));
    assert_eq!(c.ask(7), [link(7, Platform::Gba, "GAME")]);
}

#[test]
fn a_game_of_the_same_name_on_two_consoles_has_a_link_on_each() {
    let mut c = Console::new();
    c.put("Games/GB/Game.gb", b"rom");
    c.put("Games/GBC/Game.gb", b"rom");
    c.there(7, "gb", "Game.gb", Some(3));
    c.there(8, "gbc", "Game.gb", Some(3));
    assert_eq!(c.ask(8), [link(8, Platform::Gbc, "Game")]);
    let both = [
        link(8, Platform::Gbc, "Game"),
        link(7, Platform::Gb, "Game"),
    ];
    assert_eq!(c.ask(7), both);
    c.put("Saves/GB/Game.sav", b"gb");
    c.put("Saves/GBC/Game.sav", b"gbc");
    assert_eq!(c.pass(), [(8, b"gbc".to_vec()), (7, b"gb".to_vec())]);
}

/// The patched cart is made of the same file, and has a save of its own.
#[test]
fn a_patched_game_keeps_its_save_to_itself() {
    let mut c = Console::new();
    c.put("Games/GBA/Game.gba", b"rom");
    c.put("Patches/GBA/Game/FR.bps", b"patch");
    c.there(7, "gba", "Game.gba", Some(3));
    assert_eq!(c.ask(7), [link(7, Platform::Gba, "Game")]);
    c.put("Saves/GBA/Game [FR].sav", b"patched");
    assert_eq!(c.pass(), []);
    c.put(SAV, b"mine");
    assert_eq!(c.pass(), [(7, b"mine".to_vec())]);
}

#[test]
fn a_link_to_another_game_of_the_server_stays() {
    let mut c = Console::new();
    c.put("Games/GBA/Game.gba", b"rom");
    c.put("Games/GBA/Other.gba", b"rom");
    c.there(7, "gba", "Game.gba", Some(3));
    c.there(9, "gba", "Game.gba", Some(3));
    let first = [link(7, Platform::Gba, "Game")];
    assert_eq!(c.ask(7), first);
    assert_eq!(c.ask(9), first);
    // Renamed on the server since: its game is still the one here.
    c.there(7, "gba", "Other.gba", Some(3));
    assert_eq!(c.ask(7), first);
}

/// A link whose game is gone, was replaced, or is of a server left since, says nothing any more.
#[test]
fn a_link_that_no_longer_holds_gives_way() {
    let gone = link(7, Platform::Gba, "Gone");
    let replaced = Link {
        size: 4,
        ..link(9, Platform::Gba, "Game")
    };
    let left = Link {
        server: server_key("https://left"),
        ..link(9, Platform::Gba, "Game")
    };
    for old in [gone, replaced, left] {
        let mut c = Console::new();
        c.put("Games/GBA/Game.gba", b"rom");
        c.there(7, "gba", "Game.gba", Some(3));
        links::note(c.d.path(), old).unwrap();
        assert_eq!(c.ask(7), [link(7, Platform::Gba, "Game")]);
    }
}

/// Both sides have a save the first time: the later one is played, the other copied.
#[test]
fn the_first_time_the_later_save_wins_and_the_other_is_copied() {
    // Whether the server's game was on this card before, under any save.
    for known in [false, true] {
        for (at, wins) in [(50, &b"theirs"[..]), (500, b"mine")] {
            let mut c = Console::new();
            c.put("Games/GBA/Game.gba", b"rom");
            c.there(7, "gba", "Game.gba", Some(3));
            c.server.0.lock().unwrap().saves = [(7, b"theirs".to_vec())].into();
            c.plays(SAV, b"mine", at);
            if known {
                let agreed = Agreed {
                    print: [7; 32],
                    save_id: 7,
                };
                let key = server_key(&conf().origin());
                let mut book = Book::default();
                book.note(c.d.path(), &key, 7, Kind::Plain, agreed).unwrap();
            }
            c.ask(7);
            let sent = c.pass();
            assert_eq!(c.read(SAV), wins, "{known}");
            let lost = [&b"mine"[..], b"theirs"].into_iter().find(|s| *s != wins);
            assert_eq!(c.copies(), [lost.unwrap()], "{known}");
            assert_eq!(sent.len(), usize::from(wins == b"mine"), "{known}");
        }
    }
}

#[test]
fn the_first_time_a_save_only_there_comes() {
    let mut c = Console::new();
    c.put("Games/GBA/Game.gba", b"rom");
    c.there(7, "gba", "Game.gba", Some(3));
    c.server.0.lock().unwrap().saves = [(7, b"theirs".to_vec())].into();
    c.ask(7);
    assert_eq!(c.pass(), []);
    assert_eq!(c.read(SAV), b"theirs");
}

/// What both sides last agreed on is kept: the save played since is not a conflict.
#[test]
fn a_linked_game_asked_for_again_changes_nothing() {
    let mut c = Console::new();
    c.put("Games/GBA/Game.gba", b"rom");
    c.there(7, "gba", "Game.gba", Some(3));
    c.server.0.lock().unwrap().saves = [(7, b"theirs".to_vec())].into();
    let linked = c.ask(7);
    c.pass();
    c.plays(SAV, b"played", 50);
    assert_eq!(c.ask(7), linked);
    assert_eq!(c.pass(), [(7, b"played".to_vec())]);
    assert_eq!(c.copies().len(), 0);
}

/// With the links unreadable nothing is written over them, and the game is said to be there.
#[test]
fn links_that_do_not_read_are_left_alone() {
    let mut c = Console::new();
    c.put("Games/GBA/Game.gba", b"rom");
    c.there(7, "gba", "Game.gba", Some(3));
    std::fs::create_dir_all(c.d.path().join(links::GAMES)).unwrap();
    c.server.0.lock().unwrap().asked = Some(Install {
        id: "r7".into(),
        rom_id: 7,
        file_ids: Vec::new(),
    });
    let task = c.runner.claim(&mut |_| {}).unwrap();
    let result = task.run(&mut |_| {});
    c.runner.ran("r7", result, &mut |_| {});
    assert!(c.d.path().join(links::GAMES).is_dir());
}

/// What was noted of the state of the game that had this id says nothing of this one's.
#[test]
fn a_game_linked_starts_over_for_its_state() {
    use slot::romm::state_book::{Book, Entry};
    let mut c = Console::new();
    c.put("Games/GBA/Game.gba", b"rom");
    c.there(7, "gba", "Game.gba", Some(3));
    let key = server_key(&conf().origin());
    let entry = Entry {
        core_print: [7; 32],
        rom_size: 3,
        state: None,
        got: 9,
    };
    Book::default().note(c.d.path(), &key, 7, entry).unwrap();
    c.ask(7);
    assert_eq!(Book::load(c.d.path()).of(&key, 7), None);
}
