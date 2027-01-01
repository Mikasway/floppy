//! What changed on a Famicom disk: Nestopia has its file in the console's memory, and slot writes
//! it on the card as any other, whatever the card does during the game. What goes the same way as
//! a Neo Geo romset's save is in `romset_saves.rs`.
mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use slot::app::Phase;
use slot::audio::StubSink;
use slot::card_log::CardWrites;
use slot::core_file::CoreFile;
use slot::held_saves::{HeldSaves, Job, Resume};
use slot::persist::Snapshot;
use slot::save_shelter::Place;
use slot::session::Session;
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Core, Platform, SlotState, StateRing};

const NAME: &str = "Saves/Zelda.sav";
const DISK: &str = "Games/NES/Zelda.fds";

/// A UPS patch as the core writes it, of a disk of 8 bytes: 0 for one that changes nothing.
fn save(n: u8) -> Vec<u8> {
    let mut out = b"UPS1\x88\x88".to_vec();
    if n != 0 {
        out.extend([0x80, n, 0]);
    }
    out.extend([0; 8]);
    out.extend(crc32fast::hash(&out).to_le_bytes());
    out
}

/// Built once: every test has its own copy.
fn core() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("disk_core-{}.{}", std::process::id(), std::env::consts::DLL_EXTENSION));
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/disk_core.rs");
        let built = Command::new("rustc")
            .args(["--edition", "2021", "--crate-type", "cdylib", "--crate-name", "disk", "-o"])
            .args([&out, &source])
            .status();
        assert!(built.expect("rustc").success());
        out
    })
}

struct Console {
    card: tempfile::TempDir,
    own: tempfile::TempDir,
    _alone: MutexGuard<'static, ()>,
}

impl Console {
    /// With no game yet.
    fn empty() -> Console {
        let alone = common::core_lock();
        let own = tempfile::tempdir().unwrap();
        std::fs::create_dir(own.path().join("run")).unwrap();
        std::env::set_var("SLOT_RUN", own.path().join("run"));
        let c = Console { card: tmp_root_with_carts(&[]), own, _alone: alone };
        c.put("BIOS/disksys.rom", &[1; 0x200]);
        let to = format!("System/nestopia_libretro.{}", std::env::consts::DLL_EXTENSION);
        std::fs::create_dir_all(c.root().join("System")).unwrap();
        std::fs::copy(core(), c.root().join(to)).unwrap();
        let state = SlotState { clock_set: true, language_picked: true, ..SlotState::default() };
        write_slot_state(c.root(), &state).unwrap();
        slot::root::ensure(c.root());
        c
    }

    fn new() -> Console {
        let c = Console::empty();
        c.put(DISK, &[1; 0x200]);
        c
    }

    fn root(&self) -> &Path {
        self.card.path()
    }

    fn put(&self, name: &str, bytes: &[u8]) {
        let path = self.root().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn on_card(&self) -> Option<Vec<u8>> {
        std::fs::read(self.root().join(NAME)).ok()
    }

    fn work(&self) -> PathBuf {
        self.own.path().join("run/slot-saves")
    }

    fn place(&self) -> Place {
        Place::sound(self.own.path().join("shelter"))
    }

    fn sheltered(&self, end: &str) -> bool {
        let files = std::fs::read_dir(self.place().dir).into_iter().flatten().flatten();
        files.into_iter().any(|f| f.path().extension().is_some_and(|e| e == end))
    }

    fn playing(&self) -> Session {
        let place = Some(self.place());
        let mut s = Session::boot_sheltered(self.root().to_owned(), Box::new(StubSink::new()), place);
        play(&mut s);
        s
    }

    fn state(&self) -> Option<Vec<u8>> {
        let ring = StateRing::new(self.root(), Platform::Nes, Core::Nestopia, "Zelda");
        ring.read_resume().unwrap()
    }

    fn block(&self) {
        std::fs::rename(self.root().join("Saves"), self.root().join("away")).unwrap();
        std::fs::write(self.root().join("Saves"), b"").unwrap();
    }

    fn unblock(&self) {
        std::fs::remove_file(self.root().join("Saves")).unwrap();
        std::fs::rename(self.root().join("away"), self.root().join("Saves")).unwrap();
    }

    fn held(&self) -> (HeldSaves, CardWrites) {
        let (held, card) = <(HeldSaves, CardWrites)>::default();
        held.open_shelter(&self.place(), self.root(), &card);
        (held, card)
    }

    fn job(&self, sav: Vec<u8>) -> Job {
        Job {
            root: self.root().to_owned(),
            platform: Platform::Nes,
            core: Core::Nestopia,
            stem: "Zelda".to_owned(),
            sav: Some(sav),
            resume: Resume::Keep,
            verb: "test",
        }
    }

    fn copies(&self) -> Vec<Vec<u8>> {
        fn all(dir: &Path, out: &mut Vec<Vec<u8>>) {
            for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                match f.path().is_dir() {
                    true => all(&f.path(), out),
                    false => out.push(std::fs::read(f.path()).unwrap()),
                }
            }
        }
        let mut out = Vec::new();
        all(&self.root().join("Backups/saves"), &mut out);
        out
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        std::env::remove_var("SLOT_RUN");
    }
}

fn until(s: &mut Session, what: &str, done: impl Fn(&Session) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(s) {
        assert!(Instant::now() < end, "never {what}: {:?}", s.app().phase());
        std::thread::sleep(Duration::from_millis(1));
        s.update(1.0 / 60.0);
    }
}

fn play(s: &mut Session) {
    s.app_mut().apply(Action::Insert);
    until(s, "played", |s| matches!(s.app().phase(), Phase::Playing { .. }) && s.has_core());
}

/// Back on the shelf, and nothing left to write.
fn out(s: &mut Session) {
    s.app_mut().apply(Action::Eject);
    until(s, "back", |s| matches!(s.app().phase(), Phase::Shelf) && !s.has_core());
    s.app_mut().finish_writes();
    // Taken out too soon for it to be: the next start would think the game took slot down.
    s.app_mut().clear_loading_mark();
}

#[test]
fn the_core_has_the_cards_disk_and_the_card_gets_it_back_once_it_is_closed() {
    let c = Console::new();
    c.put(NAME, &save(5));
    // FCEUmm's, the whole disk: none of this core's business.
    c.put("Saves/NES/Zelda.sav", &[3; 64]);
    let mut s = c.playing();
    assert_eq!(std::fs::read(c.work().join("Zelda.sav")).unwrap(), save(5));
    s.emu().unwrap().snapshot().reset();
    s.app_mut().flush_resume();
    assert_eq!(c.on_card(), Some(save(5)), "written before the core wrote any");
    out(&mut s);
    assert_eq!(c.on_card(), Some(save(6)));
    assert!(!c.work().exists(), "left in memory");
    assert_eq!(std::fs::read(c.root().join("Saves/NES/Zelda.sav")).unwrap(), [3; 64]);
    assert!(c.copies().is_empty());
}

/// Opening a game for two loads it again: what the core writes as it closes is the newest.
#[test]
fn a_disk_loaded_again_to_host_goes_on_from_what_the_core_wrote_as_it_closed() {
    let c = Console::new();
    let _link = common::link_port_lock();
    c.put(NAME, &save(5));
    let mut s = c.playing();
    let launches = s.launches();
    s.app_mut().apply(Action::GameMenu);
    s.app_mut().apply(Action::GbaDown(Btn::A));
    until(&mut s, "loaded again", |s| s.launches() > launches && s.has_core());
    assert_eq!(c.on_card(), Some(save(6)), "lost as the game was loaded again");
    until(&mut s, "given back", |_| c.work().join("Zelda.sav").exists());
    assert_eq!(std::fs::read(c.work().join("Zelda.sav")).unwrap(), save(6));
}

/// The joiner's core plays the host's machine. Given up, the game is loaded again as its own.
#[test]
fn the_joiner_of_a_game_for_two_keeps_nothing_of_it_on_its_disk() {
    let c = Console::new();
    let _link = common::link_port_lock();
    c.put(NAME, &save(5));
    let mut s = c.playing();
    s.app_mut().apply(Action::GameMenu);
    s.app_mut().apply(Action::GbaDown(Btn::Right));
    s.app_mut().apply(Action::GbaDown(Btn::A));
    until(&mut s, "loaded to join", |s| s.launches() == 2 && s.has_core());
    assert_eq!(s.app().link_player(), Some(1));
    assert_eq!(c.on_card(), Some(save(6)), "lost as the game was loaded to join");
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(5));
        s.update(1.0 / 60.0);
        assert!(!c.work().join("Zelda.sav").exists(), "the joiner's own save in the host's game");
    }
    s.app_mut().apply(Action::GbaDown(Btn::B));
    until(&mut s, "its own again", |s| s.launches() == 3 && s.has_core());
    assert_eq!(c.on_card(), Some(save(6)), "the host's game on the joiner's card");
    until(&mut s, "given back", |_| c.work().join("Zelda.sav").exists());
    assert_eq!(std::fs::read(c.work().join("Zelda.sav")).unwrap(), save(6));
    assert!(c.copies().is_empty());
}

/// Only its `.zip` is known when the game goes in.
#[test]
fn a_disk_in_a_zip_is_one_too() {
    let c = Console::empty();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("Another name.fds", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(&[1; 0x200]).unwrap();
    c.put("Games/NES/Zelda.zip", &zip.finish().unwrap().into_inner());
    let mut s = c.playing();
    c.block();
    out(&mut s);
    assert_eq!(s.app().failing_save().unwrap().0, "Zelda.sav");
    // Put in again before the card takes it.
    play(&mut s);
    assert_eq!(std::fs::read(c.work().join("Zelda.sav")).unwrap(), save(1));
    c.unblock();
    out(&mut s);
    s.app_mut().settle_saves();
    assert!(c.on_card().is_some_and(|sav| sav == save(1) || sav == save(2)), "{:?}", c.on_card());
}

#[test]
fn a_cartridge_on_the_same_core_keeps_its_own_way() {
    let c = Console::empty();
    c.put("Games/NES/Metroid.nes", &[1; 0x200]);
    c.put("Saves/NES/Metroid.sav", &[5; 32]);
    let mut s = c.playing();
    let saves = |s: &Session| s.emu().unwrap().snapshot().save_ram().is_some_and(|sav| sav[0] == 6);
    until(&mut s, "saved", saves);
    out(&mut s);
    let sav = std::fs::read(c.root().join("Saves/NES/Metroid.sav")).unwrap();
    assert_eq!((sav[0], &sav[1..]), (6, &[5; 31][..]));
    assert!(!c.root().join("Saves/Metroid.sav").exists());
}

#[test]
fn a_card_that_refuses_costs_nothing() {
    let c = Console::new();
    c.put(NAME, &save(5));
    let mut s = c.playing();
    c.block();
    out(&mut s);
    assert_eq!(s.app().failing_save().unwrap().0, "Zelda.sav");
    // A slot from before this looks at no such file: it would put it in `Saves/NES`.
    assert!(c.sheltered("disk") && !c.sheltered("save"));
    drop(s);
    c.unblock();
    let (held, _) = c.held();
    assert!(held.is_empty() && held.missing().is_none());
    assert_eq!(c.on_card(), Some(save(6)));
    assert!(!c.sheltered("disk"));
}

#[test]
fn only_a_whole_disk_reaches_the_card() {
    // Cut; then whole, in a folder that has no room left: its sum tells, the room does not.
    for (how, want) in [(2, save(5)), (3, save(6))] {
        let c = Console::new();
        c.put(DISK, &[how; 0x200]);
        c.put(NAME, &save(5));
        let mut s = c.playing();
        out(&mut s);
        assert_eq!(c.on_card(), Some(want), "{how}");
        assert_eq!(s.app().failing_save(), None);
    }
}

/// The core writes nothing then: what came on the card meanwhile stays.
#[test]
fn a_disk_that_did_not_change_is_not_written() {
    let c = Console::new();
    c.put(DISK, &[4; 0x200]);
    c.put(NAME, &save(5));
    let mut s = c.playing();
    c.put(NAME, &save(8));
    out(&mut s);
    assert_eq!(c.on_card(), Some(save(8)));
    assert!(c.copies().is_empty());
}

/// The console goes off without a word. In the game, the core alone had nothing on the card
/// either: the state has the disk. The same between the eject and the last write.
#[test]
fn a_power_cut_costs_no_more_than_when_the_core_wrote_on_the_card() {
    let c = Console::new();
    c.put(NAME, &save(5));
    let mut s = c.playing();
    let end = Instant::now() + Duration::from_secs(20);
    while c.state().is_none_or(|state| state != [6, 1]) {
        assert!(Instant::now() < end, "the state never had the disk");
        std::thread::sleep(Duration::from_millis(1));
        s.app_mut().flush_resume();
    }
    assert_eq!(c.on_card(), Some(save(5)));
    out(&mut s);
    drop(s);
    // As if the last write never was.
    c.put(NAME, &save(5));
    let mut s = c.playing();
    out(&mut s);
    assert_eq!(c.on_card(), Some(save(6)), "started again from the older one");
}

/// The core cannot read the first and starts from the bare disk. The second is the bare disk.
#[test]
fn what_the_new_disk_loses_is_copied_first() {
    let cut = save(5)[..9].to_vec();
    for (old, new) in [(cut, save(1)), (save(5), save(0))] {
        let c = Console::empty();
        c.put(NAME, &old);
        let (held, card) = c.held();
        held.saw_core_file(CoreFile::Disk, "Zelda", Some(&old));
        assert!(held.write_closed(CoreFile::Disk, c.job(new.clone()), &card).ok);
        assert_eq!(c.on_card(), Some(new));
        assert_eq!(c.copies(), [old]);
    }
}

/// More than the shelter takes: said at the next start, in a file an older slot does not read.
#[test]
fn a_disk_lost_with_the_power_is_said() {
    let c = Console::empty();
    c.put(NAME, &save(1));
    let (held, card) = c.held();
    held.saw_core_file(CoreFile::Disk, "Zelda", Some(&save(1)));
    c.block();
    held.write_closed(CoreFile::Disk, c.job(vec![1; 17 << 20]), &card);
    assert!(c.sheltered("lost-disk") && !c.sheltered("lost"));
    drop(held);
    c.unblock();
    let (held, _) = c.held();
    assert_eq!(held.missing().unwrap().file.as_deref(), Some("Zelda.sav"));
}

#[test]
fn slot_stopped_in_the_game_has_the_last_disk() {
    let c = Console::new();
    c.put(NAME, &save(5));
    let platform = Box::new(slot_power::SimPlatform::at(c.root().to_path_buf()));
    let mut f = slot::frontend::Frontend::boot_with(platform, Box::new(StubSink::new()));
    f.app_mut().apply(Action::Insert);
    let end = Instant::now() + Duration::from_secs(20);
    while !matches!(f.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < end, "never played: {:?}", f.app().phase());
        std::thread::sleep(Duration::from_millis(1));
        f.advance(&mut NoInput);
    }
    f.stop();
    assert_eq!(c.on_card(), Some(save(6)));
}

struct NoInput;

impl slot_input::InputSource for NoInput {
    fn poll(&mut self, _: slot_input::Millis) -> Vec<slot_input::RawEvent> {
        Vec::new()
    }
}

#[test]
fn which_games_a_core_saves_by_itself() {
    let of = |core, rom: &str| CoreFile::of(core, Path::new(rom));
    assert_eq!(of(Core::Nestopia, "a/Zelda.fds"), Some(CoreFile::Disk));
    assert_eq!(of(Core::Nestopia, "a/ZELDA.FDS"), Some(CoreFile::Disk));
    assert_eq!(of(Core::Nestopia, "a/Metroid.nes"), None);
    assert_eq!(of(Core::Fceumm, "a/Zelda.fds"), None, "slot writes the whole disk");
    assert_eq!(of(Core::Fbneo, "a/kof98.zip"), Some(CoreFile::Romset));
    assert_eq!(of(Core::Geolith, "a/Slug.neo"), None);
}
