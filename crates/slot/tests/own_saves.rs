//! The cores that write their saves on the card by themselves (Neo Geo, Famicom disks, DS on
//! melonDS), and a card that refuses: said once before the game, and again once the core is closed.
mod common;

use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::time::{Duration, Instant, SystemTime};

use common::{boot, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot::audio::StubSink;
use slot::own_saves::Writer;
use slot::session::Session;
use slot_input::{Action, Btn};
use slot_store::{write_selected_core, write_slot_state, Core, Platform, SlotState};

const MIB: u64 = 1024 * 1024;

/// A game a core saves by itself, and the file it keeps.
struct Own {
    stem: &'static str,
    save: &'static str,
    whole: fn(u8) -> Vec<u8>,
}

/// As FinalBurn Neo writes it: the length of what follows, then that.
fn romset(n: u8) -> Vec<u8> {
    let mut out = b"FB1 FS1 ".to_vec();
    out.extend(100u32.to_le_bytes());
    out.extend([n; 100]);
    out
}

/// As Nestopia writes it: a UPS patch that sums itself up. A later one may be shorter.
fn disk(n: u8) -> Vec<u8> {
    let mut out = b"UPS1".to_vec();
    out.extend(vec![n; 60 - usize::from(n)]);
    out.extend(crc32fast::hash(&out).to_le_bytes());
    out
}

fn plain(n: u8) -> Vec<u8> {
    vec![n; 512]
}

const OWN: &[Own] = &[
    Own { stem: "Slug", save: "Saves/NEOGEO/Slug.nv", whole: plain },
    Own { stem: "kof98", save: "Saves/fbneo/kof98.fs", whole: romset },
    Own { stem: "Zelda", save: "Saves/Zelda.sav", whole: disk },
    #[cfg(feature = "nds")]
    Own { stem: "Mario", save: "Saves/NDS/Mario.sav", whole: plain },
];

/// Written a while ago, as the save of the last time is.
fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    let old = SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(old).unwrap();
}

struct Card {
    root: tempfile::TempDir,
    _run: tempfile::TempDir,
    _alone: MutexGuard<'static, ()>,
}

impl Card {
    fn new() -> Card {
        let alone = common::core_lock();
        let run = tempfile::tempdir().unwrap();
        std::env::set_var("SLOT_RUN", run.path());
        let root = tmp_root_with_carts(&["Emerald"]);
        for file in [
            "Games/NEOGEO/Slug.neo",
            "Games/NEOGEO/kof98.zip",
            "Games/NES/Zelda.fds",
            "Games/NES/Metroid.nes",
            #[cfg(feature = "nds")]
            "Games/NDS/Mario.nds",
            "BIOS/neogeo.zip",
            "BIOS/fbneo/neogeo.zip",
            "BIOS/disksys.rom",
        ] {
            put(root.path(), file, &[1; 0x200]);
        }
        #[cfg(feature = "nds")]
        write_selected_core(root.path(), Platform::Nds, "Mario", Core::MelonDs).unwrap();
        Card { root, _run: run, _alone: alone }
    }

    fn boot(&self, free: u64) -> App {
        let mut a = boot(self.root.path());
        a.outside_saves_mut().set_free(match free < MIB {
            true => |_| Some(MIB - 1),
            false => |_| Some(MIB),
        });
        a
    }

    fn file(&self, rel: &str) -> PathBuf {
        self.root.path().join(rel)
    }

    /// The game from its start to the shelf. `core` is what the core does as it closes.
    fn played(&self, stem: &str, probe: Option<fn(&Path) -> Result<()>>, core: impl FnOnce()) -> App {
        let mut a = self.seated(stem, probe);
        a.on_core_ready();
        until(&mut a, |a| matches!(a.phase(), Phase::Playing { .. }));
        self.out(a, core)
    }

    fn seated(&self, stem: &str, probe: Option<fn(&Path) -> Result<()>>) -> App {
        let mut a = self.boot(MIB);
        if let Some(probe) = probe {
            a.outside_saves_mut().set_probe(probe);
        }
        at(&mut a, stem);
        a.apply(Action::Insert);
        assert!(!matches!(a.phase(), Phase::Shelf), "{stem}: {:?}", a.launch_notice());
        a
    }

    fn out(&self, mut a: App, core: impl FnOnce()) -> App {
        a.apply(Action::Eject);
        until(&mut a, |a| matches!(a.phase(), Phase::Shelf));
        core();
        run(&mut a, 2);
        assert_eq!(a.failing_save(), None, "said before the core was closed");
        a.core_closed();
        run(&mut a, 2);
        a
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        std::env::remove_var("SLOT_RUN");
    }
}

fn run(a: &mut App, frames: u32) {
    for _ in 0..frames {
        a.update(1.0 / 60.0);
    }
}

fn until(a: &mut App, done: fn(&App) -> bool) {
    for _ in 0..400 {
        if done(a) {
            return;
        }
        a.update(1.0 / 60.0);
    }
    panic!("still {:?}", a.phase());
}

fn at(a: &mut App, stem: &str) {
    for _ in 0..16 {
        for _ in 0..3 {
            if a.selected_stem() == Some(stem) {
                return;
            }
            a.apply(Action::GbaDown(Btn::Right));
            a.apply(Action::GbaUp(Btn::Right));
            run(a, 60);
        }
        a.apply(Action::NextShelf);
        run(a, 90);
    }
    panic!("{stem} is on no shelf");
}

fn asked(a: &mut App) -> Option<String> {
    a.apply(Action::GbaDown(Btn::A));
    a.apply(Action::GbaUp(Btn::A));
    let said = a.launch_notice().map(|n| n.advice.clone());
    assert_eq!(said.is_some(), matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    said
}

fn no_room(_: &Path) -> Result<()> {
    Err(ErrorKind::StorageFull.into())
}

fn locked(_: &Path) -> Result<()> {
    Err(ErrorKind::ReadOnlyFilesystem.into())
}

fn broken(_: &Path) -> Result<()> {
    Err(Error::other("no"))
}

fn said(a: &App) -> Option<(String, &'static str)> {
    a.failing_save()
}

fn is(stem: &str, cause: &'static str) -> Option<(String, &'static str)> {
    Some((stem.to_owned(), cause))
}

#[test]
fn a_full_card_keeps_them_out_once() {
    let card = Card::new();
    for own in OWN {
        let mut a = card.boot(0);
        at(&mut a, own.stem);
        assert_eq!(asked(&mut a).as_deref(), Some("Free some space, or try again to play"), "{}", own.stem);
        assert_eq!(asked(&mut a), None, "{}: the player asked again", own.stem);
    }
}

/// The same consoles, when slot is the one that writes.
#[test]
fn a_game_whose_save_slot_writes_goes_in_on_a_full_card() {
    let card = Card::new();
    write_selected_core(card.root.path(), Platform::Nes, "Zelda", Core::Fceumm).unwrap();
    #[cfg(feature = "nds")]
    write_selected_core(card.root.path(), Platform::Nds, "Mario", Core::Dsperate).unwrap();
    for stem in ["Metroid", "Zelda", #[cfg(feature = "nds")] "Mario"] {
        let mut a = card.boot(0);
        at(&mut a, stem);
        assert_eq!(asked(&mut a), None, "{stem}");
    }
}

#[test]
fn a_save_left_empty_or_cut_is_said() {
    let card = Card::new();
    for own in OWN {
        let whole = (own.whole)(1);
        for (left, cause) in [(0, "empty save"), (whole.len() / 2, "card error"), (3, "card error")] {
            for had in [true, false] {
                let _ = std::fs::remove_file(card.file(own.save));
                if had {
                    put(card.root.path(), own.save, &whole);
                }
                let a = card.played(own.stem, None, || {
                    std::fs::write(card.file(own.save), &(own.whole)(2)[..left]).unwrap_or_else(|_| {
                        put(card.root.path(), own.save, &(own.whole)(2)[..left]);
                    });
                });
                // Nothing tells how long the first save of these two should be.
                let unknown = !had && left > 0 && !matches!(own.stem, "kof98" | "Zelda");
                let want = if unknown { None } else { is(own.stem, cause) };
                assert_eq!(said(&a), want, "{} had {had}, left {left}", own.stem);
            }
        }
    }
}

#[test]
fn a_whole_save_says_nothing() {
    let card = Card::new();
    for own in OWN {
        for had in [true, false] {
            let _ = std::fs::remove_file(card.file(own.save));
            if had {
                put(card.root.path(), own.save, &(own.whole)(1));
            }
            let a = card.played(own.stem, None, || put(card.root.path(), own.save, &(own.whole)(2)));
            assert_eq!(said(&a), None, "{} had {had}", own.stem);
            let dir = card.file(own.save);
            let left = std::fs::read_dir(dir.parent().unwrap()).unwrap().flatten();
            let left: Vec<_> = left.map(|f| f.file_name()).filter(|f| f.to_string_lossy().contains("room")).collect();
            assert!(left.is_empty(), "what tried the card stays on it: {left:?}");
        }
        let a = card.played(own.stem, None, || {});
        assert_eq!(said(&a), None, "{}: it did not save", own.stem);
    }
}

/// What was damaged by an earlier game was said then.
#[test]
fn a_save_damaged_before_is_not_said_again() {
    let card = Card::new();
    for own in OWN {
        put(card.root.path(), own.save, b"");
        let a = card.played(own.stem, None, || {});
        assert_eq!(said(&a), None, "{}", own.stem);
    }
    for (stem, save, bytes) in [("kof98", "Saves/fbneo/kof98.fs", romset(1)), ("Zelda", "Saves/Zelda.sav", disk(1))] {
        put(card.root.path(), save, &bytes[..bytes.len() / 2]);
        let a = card.played(stem, None, || {});
        assert_eq!(said(&a), None, "{stem}");
    }
}

/// A file of another shape than the one known is the core's own business.
#[test]
fn a_romset_save_of_another_shape_is_not_called_cut() {
    let card = Card::new();
    let a = card.played("kof98", None, || put(card.root.path(), "Saves/fbneo/kof98.fs", b"something else"));
    assert_eq!(said(&a), None);
}

#[test]
fn a_card_that_takes_nothing_once_the_core_is_closed_is_said() {
    let card = Card::new();
    let causes: [(fn(&Path) -> Result<()>, &str); 3] =
        [(no_room, "card full"), (locked, "read only"), (broken, "card error")];
    for own in OWN {
        for (probe, cause) in causes {
            put(card.root.path(), own.save, &(own.whole)(1));
            let a = card.played(own.stem, Some(probe), || {});
            assert_eq!(said(&a), is(own.stem, cause), "{}", own.stem);
            // The reason of the card before the state of the file.
            let a = card.played(own.stem, Some(probe), || put(card.root.path(), own.save, b""));
            assert_eq!(said(&a), is(own.stem, cause), "{}: emptied", own.stem);
        }
    }
}

/// Written over in the room it had: a full card lost nothing.
#[test]
fn a_full_card_that_took_the_save_all_the_same_says_nothing() {
    let card = Card::new();
    for own in OWN {
        let again = || std::fs::write(card.file(own.save), (own.whole)(2)).unwrap();
        put(card.root.path(), own.save, &(own.whole)(1));
        assert_eq!(said(&card.played(own.stem, Some(no_room), again)), None, "{}", own.stem);
        put(card.root.path(), own.save, &(own.whole)(1));
        let a = card.played(own.stem, Some(locked), again);
        assert_eq!(said(&a), is(own.stem, "read only"), "{}: another write may have been refused", own.stem);
        std::fs::remove_file(card.file(own.save)).unwrap();
        let a = card.played(own.stem, Some(no_room), again);
        assert_eq!(said(&a), is(own.stem, "card full"), "{}: a first save may be cut", own.stem);
    }
}

/// One of the files of a Neo Geo cartridge is enough.
#[test]
fn every_file_of_a_neo_geo_cartridge_is_looked_at() {
    let card = Card::new();
    for end in ["nv", "srm", "mcr", "brm"] {
        for other in ["nv", "srm", "mcr", "brm"] {
            put(card.root.path(), &format!("Saves/NEOGEO/Slug.{other}"), &plain(1));
        }
        let a = card.played("Slug", None, || put(card.root.path(), &format!("Saves/NEOGEO/Slug.{end}"), &[2; 100]));
        assert_eq!(said(&a), is("Slug", "card error"), "{end}");
    }
}

/// The file that was there fits again; the new one beside it took what was left, or did not.
#[test]
fn a_new_file_beside_one_written_over_may_be_cut_on_a_full_card() {
    let card = Card::new();
    put(card.root.path(), "Saves/NEOGEO/Slug.nv", &plain(1));
    let a = card.played("Slug", Some(no_room), || {
        std::fs::write(card.file("Saves/NEOGEO/Slug.nv"), plain(2)).unwrap();
        std::fs::write(card.file("Saves/NEOGEO/Slug.srm"), [2; 100]).unwrap();
    });
    assert_eq!(said(&a), is("Slug", "card full"));
}

/// The core had the game already and writes as it closes, played or not.
#[test]
fn a_game_taken_out_before_it_was_played_says_only_a_damaged_save() {
    let card = Card::new();
    for own in OWN {
        put(card.root.path(), own.save, &(own.whole)(1));
        let mut a = card.seated(own.stem, Some(locked));
        run(&mut a, 5);
        assert_eq!(said(&card.out(a, || {})), None, "{}", own.stem);
        let mut a = card.seated(own.stem, None);
        run(&mut a, 5);
        let a = card.out(a, || put(card.root.path(), own.save, b""));
        assert_eq!(said(&a), is(own.stem, "empty save"), "{}", own.stem);
    }
}

/// Not the card the game was started from: what was there is not looked at.
#[test]
fn another_card_is_said_only_of_a_game_that_was_played() {
    let root = tempfile::tempdir().unwrap();
    for played in [true, false] {
        let mut door = slot::outside_saves::OutsideSaves::default();
        door.begin(root.path(), Some(Writer::Geolith), "Slug");
        if !played {
            door.forget();
        }
        door.ended(root.path(), || Err(Error::other("another one")));
        assert_eq!(door.unsaved().is_some(), played);
        assert!(!root.path().join("Saves").exists(), "it was tried");
    }
}

/// With a real core, that writes only as slot closes it: the look comes after.
#[test]
fn what_a_core_writes_as_it_closes_is_looked_at() {
    let card = Card::new();
    let root = card.root.path();
    std::fs::create_dir_all(root.join("System")).unwrap();
    let core = root.join(format!("System/geolith_libretro.{}", std::env::consts::DLL_EXTENSION));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/closing_core.rs");
    let built = std::process::Command::new("rustc")
        .args(["--edition", "2021", "--crate-type", "cdylib", "--crate-name", "closing", "-o"])
        .args([&core, &source])
        .status();
    assert!(built.expect("rustc").success());
    put(root, "Saves/NEOGEO/Slug.nv", &plain(1));
    let state = SlotState { clock_set: true, language_picked: true, ..SlotState::default() };
    write_slot_state(root, &state).unwrap();
    let mut s = Session::boot_with(root.to_owned(), Box::new(StubSink::new()));
    at(s.app_mut(), "Slug");
    s.app_mut().apply(Action::Insert);
    let until = |s: &mut Session, what: &str, done: fn(&Session) -> bool| {
        let end = Instant::now() + Duration::from_secs(20);
        while !done(s) {
            assert!(Instant::now() < end, "never {what}: {:?}", s.app().phase());
            std::thread::sleep(Duration::from_millis(1));
            s.update(1.0 / 60.0);
        }
    };
    until(&mut s, "played", |s| matches!(s.app().phase(), Phase::Playing { .. }));
    assert_eq!(std::fs::read(card.file("Saves/NEOGEO/Slug.nv")).unwrap(), plain(1), "written too early");
    s.app_mut().apply(Action::Eject);
    until(&mut s, "back", |s| matches!(s.app().phase(), Phase::Shelf));
    assert_eq!(std::fs::read(card.file("Saves/NEOGEO/Slug.nv")).unwrap(), [7; 16], "not written");
    s.update(1.0 / 60.0);
    assert_eq!(said(s.app()), is("Slug", "card error"));
}
