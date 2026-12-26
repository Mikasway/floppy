//! The saves made of several files, Neo Geo cartridges and PSP games, through a server: all of
//! them or none, whatever happens on the way.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use slot::romm::links::{note, Link};
use slot::romm::save_api::{Listed, SaveApi, Version};
use slot::romm::save_book::Book;
use slot::romm::save_many::Numbers;
use slot::romm::save_pack::{md5, pack, print_of, unpack, Part, MOST_FILES};
use slot::romm::save_place::Kind;
use slot::romm::save_send::{Pass, Sender};
use slot::romm::ApiError;
use slot::save_backup::whole::{self, begin, copies, end, files_of, KEPT, MOST};
use slot::save_choice::settle::finish;
use slot::save_choice::{store as notes, Aside, Choice};
use slot_store::{Core, Platform, StateRing};
use tempfile::{tempdir, TempDir};

const HERE: &str = "here";
const PEER: &str = "bbbb0002";
const NEO: &str = "Saves/NEOGEO/mslug";
const PSP: &str = "Saves/PSP/SAVEDATA/ULES00001";
const DATA: &str = "Saves/PSP/SAVEDATA/ULES00001DATA/A.BIN";
const PARAM: &str = "Saves/PSP/SAVEDATA/ULES00001DATA/PARAM.SFO";
const SLOT2: &str = "Saves/PSP/SAVEDATA/ULES00001SLOT2/A.BIN";
const OTHER: &str = "Saves/PSP/SAVEDATA/ULES00002DATA/A.BIN";
/// 2026-01-01.
const JAN: u64 = 1_767_225_600;
const RUN: &dyn Fn() -> bool = &|| false;

type Files = BTreeMap<String, Vec<u8>>;

/// The label, the name and what it holds.
type Held = (Kind, String, Version, Vec<u8>);

#[derive(Default)]
struct Server {
    all: RefCell<Vec<Held>>,
    /// The game of each version sent, by id. The others are of the game 7.
    games: RefCell<BTreeMap<u64, u64>>,
    asked: Cell<usize>,
    fetched: Cell<usize>,
    refuses: Cell<bool>,
    /// Run while the content is on its way.
    meanwhile: RefCell<Option<Box<dyn FnOnce() + Send>>>,
}

impl SaveApi for Server {
    fn allowed(&self) -> Result<bool, ApiError> {
        Ok(true)
    }

    fn newest(&self, rom_id: u64, kind: Kind) -> Result<Listed, ApiError> {
        self.asked.set(self.asked.get() + 1);
        let all = self.all.borrow();
        let games = self.games.borrow();
        let game = |v: &Version| games.get(&v.id).copied().unwrap_or(7);
        let of_it = all
            .iter()
            .filter(|(k, _, v, _)| *k == kind && game(v) == rom_id);
        let version = of_it.map(|(_, _, v, _)| v).max_by_key(|v| (v.at, v.id));
        Ok(Listed {
            version: version.cloned(),
            now: Some(JAN + 100_000),
        })
    }

    fn content(&self, version: &Version) -> Result<Vec<u8>, ApiError> {
        self.fetched.set(self.fetched.get() + 1);
        if let Some(event) = self.meanwhile.take() {
            event();
        }
        let all = self.all.borrow();
        let found = all.iter().find(|(_, _, v, _)| v.id == version.id);
        Ok(found.unwrap().3.clone())
    }

    fn send(&self, rom_id: u64, kind: Kind, name: &str, sav: &[u8]) -> Result<u64, ApiError> {
        if self.refuses.get() {
            return Err(ApiError::Client(422));
        }
        let id = self.add(kind, name, sav);
        self.games.borrow_mut().insert(id, rom_id);
        Ok(id)
    }
}

impl Server {
    fn add(&self, kind: Kind, name: &str, sav: &[u8]) -> u64 {
        let mut all = self.all.borrow_mut();
        let id = all.len() as u64 + 1;
        // As RomM does: a zip by what it holds.
        let md5 = unpack(sav).map_or_else(|| slot_achievements::md5_hex(sav), |p| md5(&p));
        let version = Version {
            id,
            size: sav.len() as u64,
            md5,
            at: JAN + id * 100,
        };
        all.push((kind, name.into(), version, sav.to_vec()));
        id
    }

    fn count(&self) -> usize {
        self.all.borrow().len()
    }

    /// The label, the name and the files of the last one.
    fn last(&self) -> (Kind, String, Files) {
        let all = self.all.borrow();
        let (kind, name, _, sav) = all.last().unwrap();
        let files = unpack(sav).unwrap().into_iter();
        (
            *kind,
            name.clone(),
            files.map(|p| (p.name, p.bytes)).collect(),
        )
    }
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let part = |(name, bytes): &(&str, &[u8])| Part {
        name: name.to_string(),
        bytes: bytes.to_vec(),
    };
    pack(&files.iter().map(part).collect::<Vec<_>>()).unwrap()
}

fn as_files(files: &[(&str, &[u8])]) -> Files {
    let all = files
        .iter()
        .map(|(name, bytes)| (name.to_string(), bytes.to_vec()));
    all.collect()
}

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A PSP image that says it is `id`, and no more.
fn pbp(id: &str) -> Vec<u8> {
    let mut sfo = b"\0PSF\x01\x01\0\0".to_vec();
    for n in [36u32, 45, 1] {
        sfo.extend(n.to_le_bytes());
    }
    sfo.extend([0, 0, 4, 2]);
    for n in [10u32, 10, 0] {
        sfo.extend(n.to_le_bytes());
    }
    sfo.extend(format!("DISC_ID\0\0{id}\0").bytes());
    let mut out = b"\0PBP\0\0\x01\0".to_vec();
    for at in [40, 40 + sfo.len() as u32, 0, 0, 0, 0, 0, 0] {
        out.extend(at.to_le_bytes());
    }
    [out, sfo].concat()
}

struct Console(TempDir, Sender);

impl Console {
    fn new() -> Console {
        Console(tempdir().unwrap(), Sender::with_core(|| false))
    }

    fn neo(stem: &str) -> Console {
        let c = Console::new();
        c.has(Platform::NeoGeo, &format!("{stem}.neo"), b"rom", 7);
        c
    }

    fn psp() -> Console {
        let c = Console::new();
        c.has(Platform::Psp, "Lumines.pbp", &pbp("ULES00001"), 7);
        c
    }

    fn root(&self) -> &Path {
        self.0.path()
    }

    /// The game in `file`, linked to `rom_id`.
    fn has(&self, platform: Platform, file: &str, rom: &[u8], rom_id: u64) {
        put(
            self.root(),
            &format!("Games/{}/{file}", platform.dir_name()),
            rom,
        );
        let link = Link {
            rom_id,
            size: rom.len() as u64,
            server: HERE.into(),
            platform,
            stem: file.rsplit_once('.').unwrap().0.into(),
        };
        note(self.root(), link).unwrap();
    }

    /// Saved `at` seconds into the year.
    fn plays(&self, path: &str, sav: &[u8], at: u64) {
        put(self.root(), path, sav);
        let file = std::fs::File::options()
            .write(true)
            .open(self.root().join(path));
        let at = UNIX_EPOCH + Duration::from_secs(JAN + at);
        file.unwrap().set_modified(at).unwrap();
    }

    fn pass(&mut self, server: &Server) -> (Pass, usize) {
        self.pass_with(server, RUN)
    }

    fn pass_with(&mut self, server: &Server, halted: &dyn Fn() -> bool) -> (Pass, usize) {
        let pass = self.1.pass(self.0.path(), HERE, server, halted);
        (pass, self.1.took())
    }

    /// Every save on the card.
    fn saves(&self) -> Files {
        fn walk(root: &Path, dir: &Path, out: &mut Files) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    let name = path.strip_prefix(root).unwrap().to_string_lossy();
                    out.insert(name.replace('\\', "/"), std::fs::read(&path).unwrap());
                }
            }
        }
        let mut out = Files::new();
        walk(self.root(), &self.root().join("Saves"), &mut out);
        out
    }

    /// What each whole copy of `game` holds, the newest first.
    fn copies(&self, game: &str) -> Vec<Files> {
        let read = |copy: whole::Whole| {
            let one = |f: &whole::Entry| {
                let file = self.root().join(&copy.dir).join(&f.path);
                (f.path.clone(), std::fs::read(file).unwrap())
            };
            copy.files.iter().map(one).collect()
        };
        copies(self.root(), game)
            .unwrap()
            .into_iter()
            .map(read)
            .collect()
    }
}

#[test]
fn a_neo_geo_save_goes_round_two_consoles_whatever_the_game_is_called() {
    let (server, mut a, mut b) = (
        Server::default(),
        Console::neo("mslug"),
        Console::neo("Metal.Slug"),
    );
    a.plays("Saves/NEOGEO/mslug.nv", b"coins", 10);
    a.plays("Saves/NEOGEO/mslug.mcr", b"card", 10);
    a.plays("Saves/NEOGEO/mslug.sav", b"plain", 10);
    // Of another game.
    a.plays("Saves/NEOGEO/mslug2.nv", b"two", 10);
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    let sent = as_files(&[
        ("save.nv", b"coins"),
        ("save.mcr", b"card"),
        ("save.sav", b"plain"),
    ]);
    assert_eq!(server.last(), (Kind::NeoGeo, "mslug.zip".to_string(), sent));
    assert_eq!(b.pass(&server), (Pass::Done, 1));
    let came = [
        ("Saves/NEOGEO/Metal.Slug.nv", &b"coins"[..]),
        ("Saves/NEOGEO/Metal.Slug.mcr", b"card"),
        ("Saves/NEOGEO/Metal.Slug.sav", b"plain"),
    ];
    assert_eq!(b.saves(), as_files(&came));
    // Agreed on at once, however it was packed: its resume state goes with it in the same pass.
    let book = Book::load(b.root());
    let sent = unpack(&server.all.borrow()[0].3).unwrap();
    assert_eq!(
        book.of(HERE, 7, Kind::NeoGeo).unwrap().print,
        print_of(&sent)
    );
    // Received, it is not sent back, nor kept twice.
    assert_eq!(b.pass(&server), (Pass::Done, 0));
    assert_eq!((server.count(), server.fetched.get()), (1, 1));
    assert!(b.copies("Saves/NEOGEO/Metal.Slug").is_empty());

    // Played there, with no memory card any more.
    std::fs::remove_file(b.root().join("Saves/NEOGEO/Metal.Slug.mcr")).unwrap();
    b.plays("Saves/NEOGEO/Metal.Slug.nv", b"more", 20);
    b.pass(&server);
    let before = files_of(a.root(), NEO).unwrap().len();
    assert_eq!((before, a.pass(&server)), (3, (Pass::Done, 1)));
    let now = [
        ("Saves/NEOGEO/mslug.nv", &b"more"[..]),
        ("Saves/NEOGEO/mslug.sav", b"plain"),
        ("Saves/NEOGEO/mslug2.nv", b"two"),
    ];
    assert_eq!(a.saves(), as_files(&now));
    let old = [
        ("Saves/NEOGEO/mslug.nv", &b"coins"[..]),
        ("Saves/NEOGEO/mslug.mcr", b"card"),
        ("Saves/NEOGEO/mslug.sav", b"plain"),
    ];
    assert_eq!(a.copies(NEO), [as_files(&old)]);
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(server.count(), 2);
}

#[test]
fn all_the_folders_of_a_psp_game_go_together_and_no_other() {
    let (server, mut a, mut b) = (Server::default(), Console::psp(), Console::psp());
    a.plays(DATA, b"a", 10);
    a.plays(PARAM, b"sfo", 10);
    a.plays(SLOT2, b"two", 10);
    a.plays(OTHER, b"not it", 10);
    a.pass(&server);
    let sent = [
        ("ULES00001DATA/A.BIN", &b"a"[..]),
        ("ULES00001DATA/PARAM.SFO", b"sfo"),
        ("ULES00001SLOT2/A.BIN", b"two"),
    ];
    assert_eq!(
        server.last(),
        (Kind::Psp, "Lumines.zip".to_string(), as_files(&sent))
    );
    b.plays(OTHER, b"kept", 10);
    assert_eq!(b.pass(&server), (Pass::Done, 1));
    let all = [
        (DATA, &b"a"[..]),
        (PARAM, b"sfo"),
        (SLOT2, b"two"),
        (OTHER, b"kept"),
    ];
    assert_eq!(b.saves(), as_files(&all));
    assert_eq!(b.pass(&server), (Pass::Done, 0));
    assert_eq!(server.count(), 1);
}

/// Two places to save, each made on its own console.
#[test]
fn a_psp_folder_the_server_does_not_have_stays_and_goes_there_next() {
    let (server, mut b) = (Server::default(), Console::psp());
    server.add(
        Kind::Psp,
        "Lumines.zip",
        &zip(&[("ULES00001DATA/A.BIN", b"theirs")]),
    );
    b.plays(SLOT2, b"mine", 10);
    assert_eq!(b.pass(&server), (Pass::Done, 1));
    let both = as_files(&[(DATA, b"theirs"), (SLOT2, b"mine")]);
    assert_eq!(b.saves(), both);
    assert_eq!(b.pass(&server), (Pass::Done, 0));
    let sent = [
        ("ULES00001DATA/A.BIN", &b"theirs"[..]),
        ("ULES00001SLOT2/A.BIN", b"mine"),
    ];
    assert_eq!((server.count(), server.last().2), (2, as_files(&sent)));
    b.pass(&server);
    assert_eq!(server.count(), 2);
}

#[test]
fn two_saves_played_apart_are_both_found_again() {
    for (at, wins) in [(50, false), (150, true)] {
        let (server, mut a) = (Server::default(), Console::psp());
        // Of the second 100.
        server.add(
            Kind::Psp,
            "Lumines.zip",
            &zip(&[("ULES00001DATA/A.BIN", b"theirs")]),
        );
        a.plays(PARAM, b"old", 10);
        // The newest of its files dates it.
        a.plays(DATA, b"mine", at);
        let mine = as_files(&[(DATA, b"mine"), (PARAM, b"old")]);
        let theirs = as_files(&[(DATA, b"theirs")]);
        assert_eq!(a.pass(&server), (Pass::Done, usize::from(!wins)));
        let (here, copy) = if wins {
            (&mine, &theirs)
        } else {
            (&theirs, &mine)
        };
        assert_eq!(
            (&a.saves(), &a.copies(PSP)),
            (here, &vec![copy.clone()]),
            "{at}"
        );
        assert_eq!(server.count(), if wins { 2 } else { 1 });
    }
}

/// Asked again at each pass, the same loser is copied once: the others would be pushed out.
#[test]
fn a_loser_that_comes_again_is_copied_once() {
    let (server, mut a) = (Server::default(), Console::neo("mslug"));
    server.add(Kind::NeoGeo, "x.zip", &zip(&[("save.nv", b"theirs")]));
    a.plays("Saves/NEOGEO/mslug.nv", b"mine", 150);
    server.refuses.set(true);
    for _ in 0..3 {
        a.pass(&server);
    }
    assert_eq!(server.fetched.get(), 3);
    assert_eq!(
        a.copies(NEO),
        [as_files(&[("Saves/NEOGEO/mslug.nv", b"theirs")])]
    );
}

#[test]
fn a_save_the_game_could_not_have_never_comes() {
    let many: Vec<String> = (0..=MOST_FILES)
        .map(|n| format!("ULES00001DATA/{n}"))
        .collect();
    let many: Vec<(&str, &[u8])> = many.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    let neo: (&str, &[u8]) = ("save.nv", b"good");
    let psp: (&str, &[u8]) = ("ULES00001DATA/A.BIN", b"good");
    for (kind, bad) in [
        (Kind::NeoGeo, zip(&[neo, ("save.txt", b"x")])),
        (Kind::NeoGeo, zip(&[neo, ("mslug.srm", b"x")])),
        (Kind::NeoGeo, zip(&[neo, ("save.a/b.srm", b"x")])),
        (Kind::NeoGeo, zip(&[neo, ("SAVE.NV", b"x")])),
        (
            Kind::NeoGeo,
            zip(&[("save.nv", b""), ("save.srm", &[0xff; 64])]),
        ),
        (Kind::NeoGeo, zip(&[])),
        (Kind::NeoGeo, b"no zip".to_vec()),
        (Kind::Psp, zip(&[psp, ("ULES00002DATA/A.BIN", b"x")])),
        (Kind::Psp, zip(&[psp, ("A.BIN", b"x")])),
        (Kind::Psp, zip(&[psp, ("ULES00001DATA/sub/A.BIN", b"x")])),
        (
            Kind::Psp,
            zip(&[psp, ("ULES00001DATA/../../../../Config/x", b"x")]),
        ),
        (Kind::Psp, zip(&[psp, ("ULES00001DATA\\B.BIN", b"x")])),
        (Kind::Psp, zip(&[psp, ("ULES00001data/a.bin", b"x")])),
        (Kind::Psp, zip(&many)),
    ] {
        let make = || match kind {
            Kind::Psp => Console::psp(),
            _ => Console::neo("mslug"),
        };
        let what = format!(
            "{kind:?} {:?}",
            unpack(&bad).map(|p| p.last().map(|p| p.name.clone()))
        );
        let (server, mut a) = (Server::default(), make());
        server.add(kind, "x.zip", &bad);
        assert_eq!(a.pass(&server), (Pass::Done, 0), "{what}");
        assert!(
            a.saves().is_empty() && !a.root().join("Backups").exists(),
            "{what}"
        );
        // Known to be no good, it is not fetched again.
        a.pass(&server);
        assert_eq!((server.fetched.get(), server.count()), (1, 1), "{what}");
        // One here goes there in its place, and stays.
        let mut b = make();
        let path = if kind == Kind::Psp {
            DATA
        } else {
            "Saves/NEOGEO/mslug.nv"
        };
        b.plays(path, b"mine", 10);
        assert_eq!(b.pass(&server), (Pass::Done, 0), "{what}");
        assert_eq!(
            (b.saves(), server.count()),
            (as_files(&[(path, b"mine")]), 2),
            "{what}"
        );
    }
}

/// Keeps anybody from reading the file.
#[cfg(windows)]
fn unreadable(path: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::File::options()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}

#[cfg(windows)]
#[test]
fn one_file_that_does_not_read_and_none_goes() {
    for (mut a, one, two) in [
        (
            Console::neo("mslug"),
            "Saves/NEOGEO/mslug.nv",
            "Saves/NEOGEO/mslug.srm",
        ),
        (Console::psp(), DATA, PARAM),
    ] {
        let server = Server::default();
        a.plays(one, b"1", 10);
        a.plays(two, b"2", 10);
        let held = unreadable(&a.root().join(two));
        assert_eq!(a.pass(&server), (Pass::Done, 0));
        assert_eq!((server.asked.get(), server.count()), (0, 0));
        drop(held);
        a.pass(&server);
        assert_eq!(server.last().2.len(), 2);
    }
}

/// Its size is read first: a file as big is never opened.
#[test]
fn a_save_that_could_not_come_back_does_not_go() {
    let big = |a: &Console, size: u64| {
        put(a.root(), DATA, b"");
        let file = std::fs::File::options()
            .write(true)
            .open(a.root().join(DATA));
        file.unwrap().set_len(size).unwrap();
    };
    let (server, mut a) = (Server::default(), Console::psp());
    a.plays(PARAM, b"x", 10);
    big(&a, MOST);
    a.pass(&server);
    assert_eq!((server.asked.get(), server.count()), (0, 0));
    big(&a, MOST - 1);
    a.pass(&server);
    assert_eq!(server.count(), 1);

    let (server, mut a) = (Server::default(), Console::psp());
    for n in 0..=MOST_FILES {
        put(a.root(), &format!("{PSP}DATA/{n}"), b"x");
    }
    a.pass(&server);
    assert_eq!((server.asked.get(), server.count()), (0, 0));
    std::fs::remove_file(a.root().join(format!("{PSP}DATA/0"))).unwrap();
    a.pass(&server);
    assert_eq!(server.count(), 1);

    // Nothing in it packs any smaller: the zip is more than its files.
    let (server, mut a) = (Server::default(), Console::psp());
    let mut n = 1u64;
    let noise = (0..MOST / 8).flat_map(|_| {
        n ^= n << 13;
        n ^= n >> 7;
        n ^= n << 17;
        n.to_le_bytes()
    });
    put(a.root(), DATA, &noise.collect::<Vec<u8>>());
    a.pass(&server);
    assert_eq!((server.asked.get(), server.count()), (0, 0));

    // What the other end would refuse.
    let (server, mut a) = (Server::default(), Console::psp());
    a.plays(DATA, b"x", 10);
    a.plays(&format!("{PSP}DATA/sub/A.BIN"), b"x", 10);
    a.pass(&server);
    assert_eq!(server.count(), 0);
}

#[test]
fn what_a_computer_leaves_in_a_folder_is_not_of_the_save() {
    let (server, mut a) = (Server::default(), Console::psp());
    a.plays(DATA, b"a", 10);
    a.plays(&format!("{PSP}DATA/.DS_Store"), b"x", 10);
    a.pass(&server);
    assert_eq!(server.last().2, as_files(&[("ULES00001DATA/A.BIN", b"a")]));
}

#[test]
fn a_save_that_holds_nothing_does_not_go() {
    let (server, mut a) = (Server::default(), Console::neo("mslug"));
    a.plays("Saves/NEOGEO/mslug.nv", &[0; 512], 10);
    a.plays("Saves/NEOGEO/mslug.mcr", &[0xff; 512], 10);
    a.pass(&server);
    assert_eq!((server.asked.get(), server.count()), (1, 0));
    // It gives way to one that does, copied all the same.
    server.add(Kind::NeoGeo, "x.zip", &zip(&[("save.nv", b"theirs")]));
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.saves(), as_files(&[("Saves/NEOGEO/mslug.nv", b"theirs")]));
}

#[test]
fn a_save_halfway_through_a_change_is_left_alone() {
    for (make, game, path) in [
        (
            (|| Console::neo("mslug")) as fn() -> Console,
            NEO,
            "Saves/NEOGEO/mslug.nv",
        ),
        (Console::psp, PSP, DATA),
    ] {
        for who in [PEER, whole::BAG, whole::WEB] {
            let (server, mut a) = (Server::default(), make());
            a.plays(path, b"half", 10);
            begin(a.root(), whole::SYNC, who, game).unwrap();
            assert_eq!(a.pass(&server), (Pass::Done, 0));
            assert_eq!((server.asked.get(), server.count()), (0, 0), "{who}");
            end(a.root(), who);
            a.pass(&server);
            assert_eq!(server.count(), 1, "{who}");
        }
        // Another game's changes nothing.
        let (server, mut a) = (Server::default(), make());
        a.plays(path, b"mine", 10);
        begin(
            a.root(),
            whole::SYNC,
            PEER,
            &game.replace("mslug", "kof").replace("0001", "0009"),
        )
        .unwrap();
        a.pass(&server);
        assert_eq!(server.count(), 1);
    }
}

/// The page never says it is done.
#[test]
fn a_page_quiet_for_long_is_done() {
    let a = Console::neo("mslug");
    a.plays("Saves/NEOGEO/mslug.nv", b"x", 10);
    begin(a.root(), whole::WEB, whole::WEB, NEO).unwrap();
    assert!(whole::under_way(a.root(), NEO).unwrap());
    let dir = copies(a.root(), NEO).unwrap().remove(0).dir;
    let marker = std::fs::File::options()
        .write(true)
        .open(a.root().join(dir).join("open.txt"));
    marker
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(121))
        .unwrap();
    assert!(!whole::under_way(a.root(), NEO).unwrap());
}

/// The copy `files` of the save of `game`, noted for the player to say, or as being put back.
fn noted(root: &Path, game: &str, files: &[(&str, &[u8])], back: bool) -> Vec<Aside> {
    let aside = |(path, bytes): &(&str, &[u8])| {
        let copy = format!("{}/2026-01-01/{JAN}-sync/{path}", whole::WHOLE);
        put(root, &copy, bytes);
        Aside {
            path: path.to_string(),
            copy,
        }
    };
    let choice = Choice {
        game: game.into(),
        from: PEER.into(),
        files: files.iter().map(aside).collect(),
        back,
        ..Choice::default()
    };
    notes::save(root, std::slice::from_ref(&choice)).unwrap();
    choice.files
}

#[test]
fn a_save_the_player_is_asked_about_is_left_alone() {
    for (mut a, game, path) in [
        (Console::neo("mslug"), NEO, "Saves/NEOGEO/mslug.srm"),
        (Console::psp(), PSP, DATA),
    ] {
        let server = Server::default();
        a.plays(path, b"in place", 10);
        noted(a.root(), game, &[(path, b"the other")], false);
        a.pass(&server);
        assert_eq!((server.asked.get(), server.count()), (0, 0), "{game}");
        notes::forget(a.root(), game).unwrap();
        a.pass(&server);
        assert_eq!(server.count(), 1, "{game}");
    }
    // A sync asks about one file, not about the game.
    let (server, mut a) = (Server::default(), Console::neo("mslug"));
    let srm = "Saves/NEOGEO/mslug.srm";
    a.plays(srm, b"in place", 10);
    let text = format!(r#"{{"version":1,"choices":[{{"game":"{srm}"}}]}}"#);
    put(a.root(), notes::FILE, text.as_bytes());
    a.pass(&server);
    assert_eq!((server.asked.get(), server.count()), (0, 0));
}

/// The console goes off after any of the files: what the next start leaves is all of the new one.
#[test]
fn cut_at_any_file_the_save_is_whole_after_the_start() {
    let new: [(&str, &[u8]); 3] = [(DATA, b"new"), (PARAM, b"new"), (SLOT2, b"new")];
    for done in 0..=new.len() {
        let (server, mut a) = (Server::default(), Console::psp());
        for (path, _) in new {
            a.plays(path, b"old", 10);
        }
        let files = noted(a.root(), PSP, &new, true);
        for file in &files[..done] {
            std::fs::copy(a.root().join(&file.copy), a.root().join(&file.path)).unwrap();
        }
        // Not one of the two saves yet.
        a.pass(&server);
        assert_eq!(server.asked.get(), 0, "{done}");
        finish(a.root());
        assert_eq!(a.saves(), as_files(&new), "{done}");
        a.pass(&server);
        assert_eq!(server.count(), 1, "{done}");
    }
}

#[test]
fn no_copy_no_change() {
    let theirs = zip(&[("ULES00001DATA/A.BIN", b"theirs")]);
    for at in [10, 150] {
        let (server, mut a) = (Server::default(), Console::psp());
        server.add(Kind::Psp, "x.zip", &theirs);
        a.plays(DATA, b"mine", at);
        // No folder can be made there.
        put(a.root(), "Backups", b"");
        assert_eq!(a.pass(&server), (Pass::Done, 0));
        assert_eq!(a.saves(), as_files(&[(DATA, b"mine")]));
        // Nor does the one here take the place of one that would be lost.
        assert_eq!(server.count(), 1, "{at}");
        std::fs::remove_file(a.root().join("Backups")).unwrap();
        a.pass(&server);
        assert_eq!(a.copies(PSP).len(), 1);
    }
}

#[test]
fn a_save_that_changed_on_the_way_stays() {
    let theirs = zip(&[("ULES00001DATA/A.BIN", b"theirs")]);
    let events: [fn(&Path); 3] = [
        |root| put(root, DATA, b"played"),
        |root| put(root, SLOT2, b"played"),
        |root| begin(root, whole::SYNC, PEER, PSP).unwrap(),
    ];
    for (n, event) in events.into_iter().enumerate() {
        let (server, mut a) = (Server::default(), Console::psp());
        server.add(Kind::Psp, "x.zip", &theirs);
        a.plays(DATA, b"mine", 10);
        let root = a.root().to_path_buf();
        server
            .meanwhile
            .replace(Some(Box::new(move || event(&root))));
        assert_eq!(a.pass(&server), (Pass::Done, 0), "{n}");
        assert_eq!(server.fetched.get(), 1, "{n}");
        assert!(a.saves().values().all(|b| b != b"theirs"), "{n}");
    }
}

#[test]
fn a_game_put_in_on_the_way_keeps_its_save() {
    let (server, mut a) = (Server::default(), Console::psp());
    server.add(
        Kind::Psp,
        "x.zip",
        &zip(&[("ULES00001DATA/A.BIN", b"theirs")]),
    );
    a.plays(DATA, b"mine", 10);
    static IN: AtomicBool = AtomicBool::new(false);
    server
        .meanwhile
        .replace(Some(Box::new(|| IN.store(true, SeqCst))));
    assert_eq!(a.pass_with(&server, &|| IN.load(SeqCst)), (Pass::Cut, 0));
    assert_eq!(a.saves(), as_files(&[(DATA, b"mine")]));
}

/// Geolith writes the files as it unloads.
#[test]
fn a_neo_geo_save_waits_for_its_core_to_be_gone() {
    static LOADED: AtomicBool = AtomicBool::new(false);
    let (server, mut a) = (Server::default(), Console::neo("mslug"));
    a.1 = Sender::with_core(|| LOADED.load(SeqCst));
    server.add(Kind::NeoGeo, "x.zip", &zip(&[("save.nv", b"theirs")]));
    a.plays("Saves/NEOGEO/mslug.nv", b"mine", 10);
    server
        .meanwhile
        .replace(Some(Box::new(|| LOADED.store(true, SeqCst))));
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(server.fetched.get(), 1);
    // Still there: the server is not even asked.
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(
        (
            server.asked.get(),
            a.saves()["Saves/NEOGEO/mslug.nv"].as_slice()
        ),
        (1, &b"mine"[..])
    );
    LOADED.store(false, SeqCst);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
}

#[test]
fn the_state_to_resume_goes_aside_with_the_save_it_holds() {
    let (server, mut a) = (Server::default(), Console::neo("mslug"));
    let ring = StateRing::new(a.root(), Platform::NeoGeo, Core::Geolith, "mslug");
    ring.write_resume(b"moment").unwrap();
    server.add(Kind::NeoGeo, "x.zip", &zip(&[("save.nv", b"theirs")]));
    a.plays("Saves/NEOGEO/mslug.nv", b"mine", 10);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert!(!ring.has_resume());
}

#[test]
fn a_psp_game_that_does_not_say_which_it_is_shares_nothing() {
    for rom in [&b"MComprHD"[..], b"rom", &pbp("ULES00001")[..60]] {
        let (server, mut a) = (Server::default(), Console::new());
        a.has(Platform::Psp, "Lumines.chd", rom, 7);
        a.plays(DATA, b"mine", 10);
        assert_eq!(a.pass(&server), (Pass::Done, 0));
        assert_eq!(server.asked.get(), 0);
    }
}

#[test]
fn two_games_of_one_number_share_nothing() {
    let (server, mut a) = (Server::default(), Console::psp());
    a.has(Platform::Psp, "Lumines (hack).pbp", &pbp("ULES00001"), 8);
    a.has(Platform::Psp, "Patapon.pbp", &pbp("ULES00002"), 9);
    a.plays(DATA, b"mine", 10);
    a.plays(OTHER, b"other", 10);
    a.pass(&server);
    assert_eq!((server.asked.get(), server.count()), (1, 1));
    assert_eq!(server.last().1, "Patapon.zip");
    std::fs::remove_file(a.root().join("Games/PSP/Lumines (hack).pbp")).unwrap();
    a.pass(&server);
    assert_eq!(
        (server.last().1.as_str(), server.count()),
        ("Lumines.zip", 2)
    );
}

#[test]
fn a_disc_is_read_again_only_when_its_file_changes() {
    let d = tempdir().unwrap();
    let (at, file) = (
        UNIX_EPOCH + Duration::from_secs(JAN),
        d.path().join("a.pbp"),
    );
    let write = |id: &str, more: &[u8], at: SystemTime| {
        std::fs::write(&file, [&pbp(id), more].concat()).unwrap();
        let file = std::fs::File::options().write(true).open(&file).unwrap();
        file.set_modified(at).unwrap();
    };
    let mut numbers = Numbers::default();
    let mut says = |id: &str| assert_eq!(numbers.of(&file).unwrap().as_deref(), Some(id));
    write("ULES00001", b"", at);
    says("ULES00001");
    write("ULES00002", b"", at);
    says("ULES00001");
    write("ULES00002", b"", at + Duration::from_secs(2));
    says("ULES00002");
    write("ules00003", b"1", at + Duration::from_secs(2));
    says("ULES00003");
}

/// The copies the player has are worth more than one of what is in place.
#[test]
fn saves_that_come_one_after_the_other_leave_the_ones_replaced() {
    let (server, mut a) = (Server::default(), Console::neo("mslug"));
    let nv = "Saves/NEOGEO/mslug.nv";
    a.plays(nv, b"0", 10);
    for n in 1..KEPT as u8 {
        server.add(Kind::NeoGeo, "x.zip", &zip(&[("save.nv", &[b'0' + n])]));
        assert_eq!(a.pass(&server), (Pass::Done, 1), "{n}");
    }
    let old = (0..KEPT as u8 - 1)
        .rev()
        .map(|n| as_files(&[(nv, &[b'0' + n])]));
    assert_eq!(a.copies(NEO), old.collect::<Vec<_>>());
}
