//! The saves two cores write by themselves: a Famicom disk under Nestopia, a Neo Geo romset under
//! FinalBurn Neo.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, UNIX_EPOCH};

use slot::romm::links::{note, Link};
use slot::romm::save_api::{send_path, Listed, SaveApi, Version};
use slot::romm::save_beside::{mine, take};
use slot::romm::save_book::{Agreed, Book, SAVES};
use slot::romm::save_place::Kind;
use slot::romm::save_send::{Pass, Sender};
use slot::romm::ApiError;
use slot::sync::files::allowed;
use slot_store::{Core, Platform, StateRing};
use tempfile::{tempdir, TempDir};

const HERE: &str = "here";
const DISK: &str = "Saves/Zelda.sav";
const WHOLE_DISK: &str = "Saves/NES/Zelda.sav";
const ROMSET: &str = "Saves/fbneo/mslug.fs";
/// 2026-01-01.
const JAN: u64 = 1_767_225_600;
const RUN: &dyn Fn() -> bool = &|| false;
const FDS: (Platform, Core, &str) = (Platform::Nes, Core::Nestopia, "Zelda");

/// A UPS patch as Nestopia writes one, of a disk of 8 bytes: whole, whatever `blocks` says.
fn patch(blocks: &[u8]) -> Vec<u8> {
    let mut out = [b"UPS1\x88\x88", blocks].concat();
    out.extend([1, 2, 3, 4, 5, 6, 7, 8]);
    out.extend(crc32fast::hash(&out).to_le_bytes());
    out
}

fn played(what: u8) -> Vec<u8> {
    patch(&[0x82, what, 0])
}

/// Keeps every version, each under its label.
#[derive(Default)]
struct Server {
    all: RefCell<Vec<(Kind, String, Version, Vec<u8>)>>,
    asked: RefCell<Vec<Kind>>,
    fetched: Cell<usize>,
    /// Refuses the saves, each counted.
    refuses: Cell<bool>,
    refused: Cell<usize>,
    /// Run while the content is on its way.
    meanwhile: RefCell<Option<Box<dyn FnOnce()>>>,
}

// Never sent to another thread here.
unsafe impl Send for Server {}

impl SaveApi for Server {
    fn allowed(&self) -> Result<bool, ApiError> {
        Ok(true)
    }

    fn newest(&self, _: u64, kind: Kind) -> Result<Listed, ApiError> {
        self.asked.borrow_mut().push(kind);
        let all = self.all.borrow();
        let of_it = all.iter().filter(|(k, ..)| *k == kind);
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

    fn send(&self, _: u64, kind: Kind, name: &str, sav: &[u8]) -> Result<u64, ApiError> {
        if self.refuses.get() {
            self.refused.set(self.refused.get() + 1);
            return Err(ApiError::Client(422));
        }
        Ok(self.add(kind, name, sav))
    }
}

impl Server {
    fn add(&self, kind: Kind, name: &str, sav: &[u8]) -> u64 {
        let mut all = self.all.borrow_mut();
        let id = all.len() as u64 + 1;
        let (size, md5) = (sav.len() as u64, slot_achievements::md5_hex(sav));
        let at = JAN + id * 100;
        all.push((
            kind,
            name.into(),
            Version { id, size, md5, at },
            sav.to_vec(),
        ));
        id
    }

    /// What it has: label, name and bytes, in the order they came.
    fn holds(&self) -> Vec<(Kind, String, Vec<u8>)> {
        let all = self.all.borrow();
        let one = |(k, n, _, s): &(Kind, String, Version, Vec<u8>)| (*k, n.clone(), s.clone());
        all.iter().map(one).collect()
    }
}

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn files(dir: PathBuf) -> Vec<PathBuf> {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    all.flat_map(|e| match e.path() {
        dir if dir.is_dir() => files(dir),
        file => vec![file],
    })
    .collect()
}

struct Console(TempDir, Sender);

impl Console {
    fn with(platform: Platform, file: &str) -> Console {
        let d = tempdir().unwrap();
        put(
            d.path(),
            &format!("Games/{}/{file}", platform.dir_name()),
            b"rom",
        );
        let link = Link {
            rom_id: 7,
            size: 3,
            server: HERE.into(),
            platform,
            stem: file.rsplit_once('.').unwrap().0.into(),
        };
        note(d.path(), link).unwrap();
        Console(d, Sender::with_core(|| false))
    }

    fn fds() -> Console {
        Console::with(Platform::Nes, "Zelda.fds")
    }

    fn neo() -> Console {
        Console::with(Platform::NeoGeo, "mslug.zip")
    }

    /// Saved `at` seconds into the year.
    fn plays(&self, path: &str, sav: &[u8], at: u64) {
        put(self.0.path(), path, sav);
        let file = std::fs::File::options()
            .write(true)
            .open(self.0.path().join(path));
        let at = UNIX_EPOCH + Duration::from_secs(JAN + at);
        file.unwrap().set_modified(at).unwrap();
    }

    fn pass(&mut self, server: &Server) -> (Pass, usize) {
        let pass = self.1.pass(self.0.path(), HERE, server, RUN);
        (pass, self.1.took())
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.path().join(path)).ok()
    }

    fn copies(&self) -> Vec<Vec<u8>> {
        let all = files(self.0.path().join("Backups/sync"));
        all.into_iter().map(|f| std::fs::read(f).unwrap()).collect()
    }
}

fn round_trip(make: fn() -> Console, path: &str, kind: Kind, one: &[u8], two: &[u8]) {
    let (server, mut a, mut b) = (Server::default(), make(), make());
    let name = path.rsplit('/').next().unwrap();
    a.plays(path, one, 10);
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(server.holds(), [(kind, name.to_string(), one.to_vec())]);
    assert_eq!(b.pass(&server), (Pass::Done, 1));
    assert_eq!(b.read(path).unwrap(), one);
    // Received, it is not sent back.
    assert_eq!(b.pass(&server), (Pass::Done, 0));
    assert_eq!(server.holds().len(), 1);
    b.plays(path, two, 20);
    b.pass(&server);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.read(path).unwrap(), two);
    assert_eq!(a.copies(), [one]);
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!((server.holds().len(), server.fetched.get()), (2, 2));
}

#[test]
fn the_patch_of_a_disk_goes_round_two_consoles() {
    round_trip(Console::fds, DISK, Kind::Disk, &played(1), &played(2));
}

#[test]
fn the_save_of_a_romset_goes_round_two_consoles() {
    round_trip(Console::neo, ROMSET, Kind::Romset, b"one", b"two");
}

/// FCEUmm keeps the whole disk where every other game has its save: as before.
#[test]
fn the_two_saves_of_a_disk_never_meet() {
    let (server, mut a, mut b) = (Server::default(), Console::fds(), Console::fds());
    a.plays(WHOLE_DISK, b"whole disk", 10);
    a.pass(&server);
    let whole = (Kind::Plain, "Zelda.sav".to_string(), b"whole disk".to_vec());
    assert_eq!(server.holds(), std::slice::from_ref(&whole));
    assert_eq!(b.pass(&server), (Pass::Done, 1));
    assert_eq!(b.read(WHOLE_DISK).unwrap(), b"whole disk");
    assert_eq!(b.read(DISK), None);
    b.plays(DISK, &played(1), 20);
    b.pass(&server);
    let disk = (Kind::Disk, "Zelda.sav".to_string(), played(1));
    assert_eq!(server.holds(), [whole, disk]);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.read(DISK).unwrap(), played(1));
    assert_eq!(a.read(WHOLE_DISK).unwrap(), b"whole disk");
    // Each is agreed on apart: nothing more moves.
    assert_eq!(
        (a.pass(&server), b.pass(&server)),
        ((Pass::Done, 0), (Pass::Done, 0))
    );
    assert_eq!(server.holds().len(), 2);
}

#[test]
fn a_patch_damaged_or_that_changes_nothing_is_not_sent() {
    let mut damaged = played(1);
    damaged[7] ^= 1;
    let mut other = played(1);
    other[3] = b'2';
    let end = other.len() - 4;
    let sum = crc32fast::hash(&other[..end]).to_le_bytes();
    other[end..].copy_from_slice(&sum);
    let cut = played(1)[..12].to_vec();
    for bad in [
        damaged,
        other,
        cut,
        patch(&[]),
        b"UPS1".to_vec(),
        b"whole disk".to_vec(),
    ] {
        let (server, mut a) = (Server::default(), Console::fds());
        a.plays(DISK, &bad, 10);
        assert_eq!(a.pass(&server), (Pass::Done, 0));
        assert_eq!(server.holds(), [], "{bad:?}");
        // There, it is as if there were none, and is not asked for again.
        let mut b = Console::fds();
        server.add(Kind::Disk, "Zelda.sav", &bad);
        assert_eq!(b.pass(&server), (Pass::Done, 0));
        b.pass(&server);
        assert_eq!((b.read(DISK), server.fetched.get()), (None, 1));
        // One that says something goes over it, however old.
        b.plays(DISK, &played(3), 1);
        assert_eq!(b.pass(&server), (Pass::Done, 0));
        assert_eq!(b.read(DISK).unwrap(), played(3));
        assert_eq!(server.holds().last().unwrap().2, played(3));
    }
}

/// The game reads none of the damaged one: the good one takes its place, copied all the same.
#[test]
fn a_damaged_patch_here_gives_way_and_is_copied() {
    let (server, mut a) = (Server::default(), Console::fds());
    server.add(Kind::Disk, "Zelda.sav", &played(1));
    a.plays(DISK, b"UPS1 cut", 5_000);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
    assert_eq!(a.read(DISK).unwrap(), played(1));
    assert_eq!(a.copies(), [b"UPS1 cut"]);
}

#[test]
fn two_saves_played_apart_are_both_found_again() {
    for (at, here_wins) in [(50, false), (5_000, true)] {
        for (make, path, kind) in [
            (Console::fds as fn() -> Console, DISK, Kind::Disk),
            (Console::neo, ROMSET, Kind::Romset),
        ] {
            let (server, mut a) = (Server::default(), make());
            server.add(kind, "theirs", &played(1));
            a.plays(path, &played(2), at);
            assert_eq!(a.pass(&server), (Pass::Done, usize::from(!here_wins)));
            let (wins, lost) = if here_wins { (2, 1) } else { (1, 2) };
            assert_eq!(a.read(path).unwrap(), played(wins));
            assert_eq!(a.copies(), [played(lost)]);
            assert_eq!(server.holds().last().unwrap().2, played(wins));
            assert_eq!(a.pass(&server), (Pass::Done, 0));
        }
    }
}

/// Their saves are in several files, or folders.
#[test]
fn what_is_not_in_one_file_does_not_go() {
    for (platform, file, path) in [
        (Platform::NeoGeo, "mslug.neo", "Saves/NEOGEO/mslug.nv"),
        (Platform::NeoGeo, "mslug.neo", ROMSET),
        (Platform::NeoGeo, "mslug.neo", "Saves/NEOGEO/mslug.sav"),
        (Platform::NeoGeo, "mslug.zip", "Saves/NEOGEO/mslug.sav"),
        (Platform::Psp, "mslug.iso", "Saves/PSP/mslug.sav"),
        // A cartridge has no disk to patch.
        (Platform::Nes, "mslug.nes", "Saves/mslug.sav"),
    ] {
        let (server, mut a) = (Server::default(), Console::with(platform, file));
        a.plays(path, &played(1), 10);
        assert_eq!(a.pass(&server), (Pass::Done, 0));
        assert_eq!(server.holds(), [], "{file} {path}");
        let asks = match file {
            "mslug.zip" => vec![Kind::Romset],
            "mslug.nes" => vec![Kind::Plain],
            _ => vec![],
        };
        assert_eq!(*server.asked.borrow(), asks, "{file} {path}");
    }
}

#[test]
fn the_extension_is_read_in_any_case() {
    for (platform, file, path) in [
        (Platform::Nes, "Zelda.FDS", DISK),
        (Platform::NeoGeo, "mslug.ZIP", ROMSET),
    ] {
        let (server, mut a) = (Server::default(), Console::with(platform, file));
        a.plays(path, &played(1), 10);
        a.pass(&server);
        assert_eq!(server.holds().len(), 1, "{file}");
    }
}

#[test]
fn each_save_has_a_label_of_its_own_on_the_server() {
    let all = Kind::ALL.map(|kind| send_path(7, kind));
    assert_eq!(
        all,
        [
            "/api/saves?rom_id=7&slot=floppy&emulator=floppy",
            "/api/saves?rom_id=7&slot=floppy&emulator=floppy-fds",
            "/api/saves?rom_id=7&slot=floppy&emulator=floppy-fbneo",
        ]
    );
}

/// Another console could otherwise write there what no core reads.
#[test]
fn a_sync_still_refuses_a_file_right_under_saves() {
    assert!(!allowed(DISK));
}

/// The core writes the save as it goes: until then, what is on the card is the old one.
#[test]
fn a_save_waits_for_its_core_to_be_gone() {
    static LOADED: AtomicBool = AtomicBool::new(true);
    let (server, mut a) = (Server::default(), Console::fds());
    a.1 = Sender::with_core(|| LOADED.load(SeqCst));
    a.plays(DISK, &played(1), 10);
    // It stays: nothing is read, nothing is asked.
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(server.holds(), []);
    assert_eq!(*server.asked.borrow(), [Kind::Plain]);
    let path = a.0.path().join(DISK);
    let going = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        std::fs::write(path, played(2)).unwrap();
        LOADED.store(false, SeqCst);
    });
    a.pass(&server);
    going.join().unwrap();
    assert_eq!(server.holds()[0].2, played(2));
}

/// The saves Floppy writes are on the card before the core goes: they wait for nothing.
#[test]
fn the_other_saves_do_not_wait_for_a_core() {
    let (server, mut a) = (Server::default(), Console::fds());
    a.1 = Sender::with_core(|| true);
    a.plays(WHOLE_DISK, b"whole disk", 10);
    a.pass(&server);
    assert_eq!(server.holds().len(), 1);
}

#[test]
fn a_core_loaded_while_the_save_comes_keeps_its_own() {
    static LOADED: AtomicBool = AtomicBool::new(false);
    let (server, mut a) = (Server::default(), Console::fds());
    a.1 = Sender::with_core(|| LOADED.load(SeqCst));
    server.add(Kind::Disk, "Zelda.sav", &played(1));
    a.plays(DISK, &played(2), 10);
    *server.meanwhile.borrow_mut() = Some(Box::new(|| LOADED.store(true, SeqCst)));
    assert_eq!(a.pass(&server).1, 0);
    assert_eq!((a.read(DISK).unwrap(), a.copies().len()), (played(2), 0));
    LOADED.store(false, SeqCst);
    assert_eq!(a.pass(&server), (Pass::Done, 1));
}

#[test]
fn a_save_played_while_the_other_comes_stays() {
    let (server, mut a) = (Server::default(), Console::fds());
    server.add(Kind::Disk, "Zelda.sav", &played(1));
    a.plays(DISK, &played(2), 10);
    let path = a.0.path().join(DISK);
    let since = move || std::fs::write(path, played(3)).unwrap();
    *server.meanwhile.borrow_mut() = Some(Box::new(since));
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!((a.read(DISK).unwrap(), a.copies().len()), (played(3), 0));
}

#[test]
fn a_save_here_that_does_not_read_is_left_alone() {
    let (server, mut a) = (Server::default(), Console::fds());
    server.add(Kind::Disk, "Zelda.sav", &played(1));
    std::fs::create_dir_all(a.0.path().join(DISK)).unwrap();
    assert_eq!(a.pass(&server), (Pass::Done, 0));
    assert_eq!(server.fetched.get(), 0);
    assert!(a.0.path().join(DISK).is_dir());
}

#[test]
fn a_game_put_in_ends_the_wait() {
    let (server, mut a) = (Server::default(), Console::fds());
    a.plays(DISK, &played(1), 10);
    for loaded in [(|| true) as fn() -> bool, || false] {
        a.1 = Sender::with_core(loaded);
        server.asked.borrow_mut().clear();
        // Put in once the other save was looked at.
        let halted = || !server.asked.borrow().is_empty();
        let begun = std::time::Instant::now();
        assert_eq!(a.1.pass(a.0.path(), HERE, &server, &halted), Pass::Cut);
        assert!(begun.elapsed() < Duration::from_secs(4));
        assert_eq!(*server.asked.borrow(), [Kind::Plain]);
    }
}

#[test]
fn what_is_refused_or_holds_nothing_is_told_for_each_save() {
    let (server, mut a) = (Server::default(), Console::fds());
    server.refuses.set(true);
    a.plays(WHOLE_DISK, b"whole disk", 10);
    a.plays(DISK, &played(1), 10);
    a.pass(&server);
    a.pass(&server);
    assert_eq!(server.refused.get(), 2);
    let (server, mut a) = (Server::default(), Console::fds());
    server.add(Kind::Plain, "Zelda.sav", &[0; 512]);
    server.add(Kind::Disk, "Zelda.sav", &patch(&[]));
    a.pass(&server);
    a.pass(&server);
    assert_eq!(server.fetched.get(), 2);
}

#[test]
fn a_save_that_comes_sets_aside_the_state_of_the_core_that_wrote_it() {
    for (mut a, kind, platform, core, stem) in [
        (
            Console::fds(),
            Kind::Disk,
            Platform::Nes,
            Core::Nestopia,
            "Zelda",
        ),
        (
            Console::neo(),
            Kind::Romset,
            Platform::NeoGeo,
            Core::Fbneo,
            "mslug",
        ),
    ] {
        let server = Server::default();
        server.add(kind, "theirs", &played(1));
        let ring = StateRing::new(a.0.path(), platform, core, stem);
        ring.write_resume(b"state").unwrap();
        assert_eq!(a.pass(&server), (Pass::Done, 1));
        assert_eq!(ring.read_resume().unwrap(), None, "{stem}");
    }
}

/// A card with the save `b"mine"` of a disk, and a resume state of each core.
fn card() -> TempDir {
    let d = tempdir().unwrap();
    put(d.path(), DISK, b"mine");
    for core in [Core::Nestopia, Core::Fceumm] {
        ring(&d, core).write_resume(b"state").unwrap();
    }
    d
}

fn ring(d: &TempDir, core: Core) -> StateRing {
    StateRing::new(d.path(), Platform::Nes, core, "Zelda")
}

fn resumes(d: &TempDir, core: Core) -> bool {
    ring(d, core).read_resume().unwrap().is_some()
}

fn took(d: &TempDir, halted: &dyn Fn() -> bool) -> std::io::Result<bool> {
    let seen = mine(d.path(), DISK).unwrap();
    take(d.path(), DISK, FDS, seen.as_ref(), b"theirs", JAN, halted)
}

#[test]
fn it_is_copied_and_the_other_put_in_its_place_with_its_date() {
    let d = card();
    assert!(took(&d, RUN).unwrap());
    let now = mine(d.path(), DISK).unwrap().unwrap();
    assert_eq!((now.sav, now.at), (b"theirs".to_vec(), JAN));
    let copies = files(d.path().join("Backups/sync"));
    assert_eq!(copies.len(), 1);
    assert_eq!(std::fs::read(&copies[0]).unwrap(), b"mine");
}

/// Its state would put the old save back. The other core has a save of its own.
#[test]
fn only_the_resume_state_of_its_core_is_set_aside() {
    let d = card();
    assert!(took(&d, RUN).unwrap());
    assert!(!resumes(&d, Core::Nestopia));
    assert!(resumes(&d, Core::Fceumm));
}

#[test]
fn no_copy_no_change() {
    let d = card();
    put(d.path(), "Backups/sync", b"in the way");
    assert!(took(&d, RUN).is_err());
    assert_eq!(std::fs::read(d.path().join(DISK)).unwrap(), b"mine");
    assert!(resumes(&d, Core::Nestopia));
}

#[test]
fn a_game_put_in_meanwhile_keeps_all() {
    let d = card();
    assert!(!took(&d, &|| true).unwrap());
    assert_eq!(std::fs::read(d.path().join(DISK)).unwrap(), b"mine");
    assert!(resumes(&d, Core::Nestopia));
    assert!(files(d.path().join("Backups")).is_empty());
}

#[test]
fn a_write_that_fails_gives_the_resume_state_back() {
    let d = card();
    std::fs::remove_file(d.path().join(DISK)).unwrap();
    // No folder can be made where a file is.
    put(d.path(), "Saves/fbneo", b"in the way");
    let put_in = take(
        d.path(),
        "Saves/fbneo/Zelda.fs",
        FDS,
        None,
        b"theirs",
        JAN,
        RUN,
    );
    assert!(put_in.is_err());
    assert!(resumes(&d, Core::Nestopia));
}

/// It waits for the hold a write has, then looks again at what is there.
#[test]
fn it_waits_for_who_writes_a_save() {
    let d = card();
    std::thread::scope(|s| {
        let held = slot::save_backup::exclusive();
        let going = s.spawn(|| took(&d, RUN).unwrap());
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(std::fs::read(d.path().join(DISK)).unwrap(), b"mine");
        put(d.path(), DISK, b"played since");
        drop(held);
        assert!(!going.join().unwrap());
    });
    assert_eq!(std::fs::read(d.path().join(DISK)).unwrap(), b"played since");
}

#[test]
fn an_empty_file_is_no_save() {
    let d = tempdir().unwrap();
    put(d.path(), DISK, b"");
    assert!(mine(d.path(), DISK).unwrap().is_none());
    assert!(took(&d, RUN).unwrap());
    assert_eq!(std::fs::read(d.path().join(DISK)).unwrap(), b"theirs");
}

/// A line written before there were labels is read, and written again as it was.
#[test]
fn the_book_of_before_is_kept_to_the_byte() {
    let d = tempdir().unwrap();
    let old = format!("{}\t9\t7\there\n", "07".repeat(32));
    put(d.path(), SAVES, old.as_bytes());
    let mut book = Book::load(d.path());
    let agreed = |save_id| Agreed {
        print: [7; 32],
        save_id,
    };
    assert_eq!(book.of(HERE, 7, Kind::Plain), Some(&agreed(9)));
    assert_eq!(book.of(HERE, 7, Kind::Disk), None);
    book.note(d.path(), HERE, 7, Kind::Disk, agreed(10))
        .unwrap();
    book.note(d.path(), HERE, 8, Kind::Romset, agreed(11))
        .unwrap();
    let text = std::fs::read_to_string(d.path().join(SAVES)).unwrap();
    let sum = "07".repeat(32);
    let new = format!("{sum}\t10\t7:floppy-fds\there\n{sum}\t11\t8:floppy-fbneo\there\n");
    assert_eq!(text, old + &new);
    let again = Book::load(d.path());
    assert_eq!(again.of(HERE, 7, Kind::Plain), Some(&agreed(9)));
    assert_eq!(again.of(HERE, 7, Kind::Disk), Some(&agreed(10)));
    assert_eq!(again.of(HERE, 8, Kind::Romset), Some(&agreed(11)));
    // A label of a later Floppy costs only its line.
    put(
        d.path(),
        SAVES,
        format!("{text}{sum}\t1\t7:other\there\n").as_bytes(),
    );
    assert_eq!(
        Book::load(d.path()).of(HERE, 7, Kind::Plain),
        Some(&agreed(9))
    );
}

#[test]
fn a_game_forgotten_is_with_all_its_saves() {
    let d = tempdir().unwrap();
    let mut book = Book::default();
    for (rom_id, kind) in [(7, Kind::Plain), (7, Kind::Disk), (8, Kind::Disk)] {
        let agreed = Agreed {
            print: [1; 32],
            save_id: 1,
        };
        book.note(d.path(), HERE, rom_id, kind, agreed).unwrap();
    }
    book.forget(d.path(), "another", 7).unwrap();
    assert!(book.of(HERE, 7, Kind::Disk).is_some());
    book.forget(d.path(), HERE, 7).unwrap();
    let book = Book::load(d.path());
    assert!(book.of(HERE, 7, Kind::Plain).is_none() && book.of(HERE, 7, Kind::Disk).is_none());
    assert!(book.of(HERE, 8, Kind::Disk).is_some());
}
